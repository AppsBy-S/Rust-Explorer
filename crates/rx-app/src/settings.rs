//! Ajustes que se recuerdan entre sesiones: la skin elegida y el Aspecto.
//!
//! Se guardan en `%APPDATA%\Rust Explorer\settings.toml`, un archivo de texto que
//! se puede leer y editar a mano. Si falta o está roto, se usan los valores de la
//! skin (nunca impide arrancar). Se escribe a un archivo temporal y luego se
//! renombra, para no dejar un archivo a medias si se corta la luz.

use std::path::PathBuf;

use rx_skin::{MaterialKind, ThemeKind};
use serde::{Deserialize, Serialize};

use crate::theme::{Appearance, ThemeChoice, material_from, material_to};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub skin: String,
    pub show_hidden: bool,
    /// Ajustes de Aspecto que el usuario cambió respecto a los de la skin.
    pub appearance: Option<SavedAppearance>,
    /// Dibujar con DirectX (wgpu) en vez de OpenGL. Para equipos donde OpenGL
    /// deja la ventana en blanco (algunos drivers, a veces tras suspender).
    /// Arranca más lento y usa más RAM; se aplica al reiniciar la app.
    pub compat_render: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { skin: "cristal".into(), show_hidden: false, appearance: None, compat_render: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedAppearance {
    pub material: MaterialKind,
    pub tint_opacity: f32,
    pub theme: ThemeKind,
    pub animations: bool,
    pub crt: bool,
}

impl From<Appearance> for SavedAppearance {
    fn from(a: Appearance) -> Self {
        Self {
            material: material_to(a.material),
            tint_opacity: a.tint_opacity,
            theme: match a.theme {
                ThemeChoice::System => ThemeKind::Sistema,
                ThemeChoice::Light => ThemeKind::Claro,
                ThemeChoice::Dark => ThemeKind::Oscuro,
            },
            animations: a.animations,
            crt: a.crt,
        }
    }
}

impl From<SavedAppearance> for Appearance {
    fn from(s: SavedAppearance) -> Self {
        Self {
            material: material_from(s.material),
            tint_opacity: s.tint_opacity.clamp(0.0, 1.0),
            theme: match s.theme {
                ThemeKind::Sistema => ThemeChoice::System,
                ThemeKind::Claro => ThemeChoice::Light,
                ThemeKind::Oscuro => ThemeChoice::Dark,
            },
            animations: s.animations,
            crt: s.crt,
        }
    }
}

/// `%APPDATA%\Rust Explorer`: carpeta de ajustes y de skins del usuario.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Rust Explorer"))
}

/// Carpeta de skins propias del usuario (puede no existir todavía).
pub fn user_skins_dir() -> Option<PathBuf> {
    config_dir().map(|d| d.join("skins"))
}

/// Dónde buscar skins, por prioridad: las del usuario y las que se instalan junto
/// al ejecutable. Compilando desde el código fuente, el ejecutable está en
/// `target\release`, así que también se mira unos niveles más arriba: así las
/// skins del repositorio se recargan en caliente al editarlas.
pub fn skin_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = user_skins_dir().into_iter().collect();
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(4) {
            let skins = dir.join("skins");
            if skins.join("cristal").join("skin.toml").is_file() {
                dirs.push(skins);
                break;
            }
        }
    }
    dirs
}

pub fn load() -> Settings {
    let Some(file) = config_dir().map(|d| d.join("settings.toml")) else { return Settings::default() };
    std::fs::read_to_string(file).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) -> std::io::Result<()> {
    let dir = config_dir().ok_or_else(|| std::io::Error::other("no hay APPDATA"))?;
    std::fs::create_dir_all(&dir)?;
    let text = toml::to_string_pretty(s).map_err(std::io::Error::other)?;
    let tmp = dir.join("settings.toml.tmp");
    std::fs::write(&tmp, format!("# Ajustes de Rust Explorer (se guardan solos).\n{text}"))?;
    std::fs::rename(tmp, dir.join("settings.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let a = Appearance {
            material: rx_win::Material::Acrylic,
            tint_opacity: 0.5,
            theme: ThemeChoice::Dark,
            animations: false,
            crt: true,
        };
        let s = Settings { skin: "terminal".into(), show_hidden: true, appearance: Some(a.into()), compat_render: true };
        let text = toml::to_string_pretty(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(Appearance::from(back.appearance.unwrap()), a);
        // Un archivo vacío o con claves de más no rompe nada.
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
    }
}
