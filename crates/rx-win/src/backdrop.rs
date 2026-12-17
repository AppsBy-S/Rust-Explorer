//! Efecto de vidrio de la ventana (Mica / Acrylic) con DWM.
//!
//! Cómo funciona: DWM (el compositor de escritorio de Windows) pinta un material
//! detrás de la ventana. Para que se vea, nuestra app pinta su fondo con
//! transparencia; encima ponemos un "tinte" semitransparente cuya opacidad controla
//! el usuario. **Windows no permite cambiar el radio de desenfoque**: lo fija el
//! material elegido (ver PLAN.md, sección 8).
//!
//! Usamos el crate `window-vibrancy` (de los autores de Tauri), que llama a
//! `DwmSetWindowAttribute` por nosotros. No usa webviews: solo necesita el HWND.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Desenfoque suave del fondo de escritorio. Barato: DWM lo calcula una vez.
    Mica,
    /// Variante de Mica más tintada, la que usa el Explorador en las pestañas.
    MicaAlt,
    /// Desenfoque fuerte de lo que hay justo detrás de la ventana. Más caro: en
    /// algunas versiones de Windows va a tirones al mover o redimensionar la ventana.
    Acrylic,
    /// Sin efecto: fondo opaco pintado por la app.
    Solid,
}

/// Aplica el material. `dark` le dice a DWM si usar la variante oscura.
/// Se puede llamar en vivo para cambiar de material.
pub fn set_backdrop(window: &impl HasWindowHandle, material: Material, dark: bool) -> Result<(), String> {
    // Primero quitamos cualquier efecto anterior: combinar dos materiales no está definido.
    let _ = window_vibrancy::clear_mica(window);
    let _ = window_vibrancy::clear_tabbed(window);
    let _ = window_vibrancy::clear_acrylic(window);
    let result = match material {
        Material::Mica => window_vibrancy::apply_mica(window, Some(dark)),
        Material::MicaAlt => window_vibrancy::apply_tabbed(window, Some(dark)),
        // El color es el tinte de Acrylic (RGBA). Lo dejamos casi transparente porque
        // el tinte real lo pinta la app y así el usuario lo controla en vivo.
        Material::Acrylic => window_vibrancy::apply_acrylic(
            window,
            Some(if dark { (20, 20, 24, 10) } else { (240, 240, 244, 10) }),
        ),
        Material::Solid => Ok(()),
    };
    result.map_err(|e| e.to_string())
}

/// El HWND (identificador de ventana de Win32) de la ventana de la app, como
/// número. Lo necesita el portapapeles: Windows exige un "dueño" al escribir.
pub fn hwnd_of(window: &impl HasWindowHandle) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}
