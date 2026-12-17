//! Skins de Rust Explorer.
//!
//! Una skin es una carpeta con un `skin.toml` (formato documentado en `SKINS.md`).
//! Este crate solo sabe **leerlas**: no dibuja nada ni depende de egui. La app
//! traduce el modelo (`Skin`) a colores, fuentes y distribución.
//!
//! Cómo se resuelve una skin, de menos a más prioridad:
//! 1. Los valores por defecto (`Skin::default()`, que son los de "Cristal").
//! 2. La skin de la que hereda (`extends`), y la de la que hereda esa, etc.
//! 3. Lo que ponga su propio `skin.toml`.
//!
//! Así una skin puede ocupar tres líneas ("como Cristal, pero con otro acento").

#![forbid(unsafe_code)]

mod catalog;
mod color;
mod model;

pub use catalog::{BUILTIN, Catalog, Loaded, SkinInfo};
pub use color::Rgba;
pub use model::*;
