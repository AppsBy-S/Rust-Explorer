//! Dónde están las skins y cómo se resuelve una (herencia incluida).
//!
//! Se buscan, por orden, en las carpetas de `Catalog::dirs` (la de usuario y la
//! que va junto al ejecutable) y, si no están en disco, entre las **incluidas en
//! el ejecutable** (`BUILTIN`). Así la app siempre tiene sus seis skins aunque
//! alguien borre la carpeta, y una skin del usuario con el mismo nombre que una
//! incluida la sustituye (útil para retocar "cristal" sin tocar el original).

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;
use toml::{Table, Value};

use crate::model::{FORMAT, Skin};

/// Las skins que vienen con la app, metidas en el ejecutable con `include_str!`
/// (unos pocos KB). El orden es el del selector.
pub const BUILTIN: &[(&str, &str)] = &[
    ("cristal", include_str!("../../../skins/cristal/skin.toml")),
    ("terminal", include_str!("../../../skins/terminal/skin.toml")),
    ("columnas", include_str!("../../../skins/columnas/skin.toml")),
    ("synthwave", include_str!("../../../skins/synthwave/skin.toml")),
    ("nordica", include_str!("../../../skins/nordica/skin.toml")),
    ("papel", include_str!("../../../skins/papel/skin.toml")),
];

/// Una skin ya resuelta.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub id: String,
    pub skin: Skin,
    /// Su carpeta en disco (para fuentes relativas y para vigilarla). `None` si
    /// es una de las incluidas en el ejecutable y no está en disco.
    pub dir: Option<PathBuf>,
}

/// Entrada del selector de skins.
#[derive(Debug, Clone)]
pub struct SkinInfo {
    pub id: String,
    /// La skin resuelta, o el error que impide cargarla.
    pub result: Result<Loaded, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// Carpetas con skins (cada skin es una subcarpeta con `skin.toml`), por prioridad.
    pub dirs: Vec<PathBuf>,
}

/// Límite de herencia: evita bucles (a hereda de b, b de a) y cadenas absurdas.
const MAX_DEPTH: usize = 8;

impl Catalog {
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self { dirs }
    }

    /// Carga y resuelve la skin `id`.
    pub fn load(&self, id: &str) -> Result<Loaded, String> {
        let mut seen = HashSet::new();
        let (table, dir) = self.resolve(id, &mut seen)?;
        let mut merged = Table::try_from(Skin::default()).map_err(|e| e.to_string())?;
        merge(&mut merged, table);
        let mut skin = Skin::deserialize(Value::Table(merged)).map_err(|e| format!("{id}: {e}"))?;
        if skin.meta.name.is_empty() {
            skin.meta.name = id.to_string();
        }
        Ok(Loaded { id: id.to_string(), skin, dir })
    }

    /// Todas las skins disponibles: primero las incluidas (en su orden), luego las
    /// demás de disco por orden alfabético.
    pub fn list(&self) -> Vec<SkinInfo> {
        let mut ids: Vec<String> = BUILTIN.iter().map(|(id, _)| id.to_string()).collect();
        let mut extra = Vec::new();
        for dir in &self.dirs {
            let Ok(read) = std::fs::read_dir(dir) else { continue };
            for e in read.flatten() {
                let id = e.file_name().to_string_lossy().into_owned();
                if e.path().join("skin.toml").is_file() && !ids.contains(&id) && !extra.contains(&id) {
                    extra.push(id);
                }
            }
        }
        extra.sort_by_key(|s| s.to_lowercase());
        ids.extend(extra);
        ids.into_iter().map(|id| SkinInfo { result: self.load(&id), id }).collect()
    }

    /// Texto del `skin.toml` y carpeta de la skin `id`.
    fn source(&self, id: &str) -> Result<(String, Option<PathBuf>), String> {
        if !valid_id(id) {
            return Err(format!("«{id}» no es un nombre de skin válido (debe ser el nombre de una carpeta)"));
        }
        for dir in &self.dirs {
            let skin_dir = dir.join(id);
            let file = skin_dir.join("skin.toml");
            if file.is_file() {
                let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                return Ok((text, Some(skin_dir)));
            }
        }
        BUILTIN
            .iter()
            .find(|(b, _)| *b == id)
            .map(|(_, text)| (text.to_string(), None))
            .ok_or_else(|| format!("no encuentro la skin «{id}»"))
    }

    /// Tabla TOML de la skin con lo heredado ya mezclado (sin los valores por defecto).
    fn resolve(&self, id: &str, seen: &mut HashSet<String>) -> Result<(Table, Option<PathBuf>), String> {
        if !seen.insert(id.to_string()) {
            return Err(format!("herencia en bucle: «{id}» acaba heredando de sí misma"));
        }
        if seen.len() > MAX_DEPTH {
            return Err(format!("demasiados niveles de herencia (máximo {MAX_DEPTH})"));
        }
        let (text, dir) = self.source(id)?;
        let name = |e: &dyn std::fmt::Display| format!("skin «{id}», skin.toml: {e}");
        // 1. Sintaxis TOML. El error de `toml` ya dice línea y columna y muestra la línea.
        let table: Table = toml::from_str(&text).map_err(|e| name(&e))?;
        // 2. Claves y tipos válidos, todavía con posiciones (antes de mezclar,
        //    porque al mezclar se pierde de qué línea venía cada valor).
        let alone: Skin = toml::from_str(&text).map_err(|e| name(&e))?;
        if alone.format > FORMAT {
            return Err(format!(
                "la skin «{id}» usa el formato {}, y esta versión de Rust Explorer entiende hasta el {FORMAT}",
                alone.format
            ));
        }
        if alone.meta.extends.is_empty() {
            return Ok((table, dir));
        }
        let (mut parent, _) = self.resolve(&alone.meta.extends, seen)?;
        // `meta` (nombre, autor…) es de cada skin: no se hereda.
        parent.remove("meta");
        merge(&mut parent, table);
        Ok((parent, dir))
    }
}

/// Un nombre de skin es el de una carpeta: nada de rutas (`..`, barras).
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', ':'])
}

/// Mezcla `over` sobre `base`: las tablas se mezclan clave a clave (recursivo) y
/// cualquier otro valor (número, texto, lista) sustituye al de la base.
pub(crate) fn merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::model::{IconSet, KeyPreset, LayoutKind};
    use crate::Rgba;

    fn write(root: &Path, id: &str, text: &str) {
        std::fs::create_dir_all(root.join(id)).unwrap();
        std::fs::write(root.join(id).join("skin.toml"), text).unwrap();
    }

    #[test]
    fn builtin_skins_all_load() {
        let cat = Catalog::default();
        for (id, _) in BUILTIN {
            let s = cat.load(id).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!s.skin.meta.name.is_empty());
        }
        assert_eq!(cat.load("columnas").unwrap().skin.layout.kind, LayoutKind::Columnas);
        assert_eq!(cat.load("columnas").unwrap().skin.keys.preset, KeyPreset::Vim);
        assert_eq!(cat.load("terminal").unwrap().skin.icons.set, IconSet::Ascii);
    }

    #[test]
    fn missing_keys_take_defaults_and_inheritance_works() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "base", "[meta]\nname = \"Base\"\n[colors.oscuro]\naccent = \"#FF0000\"\n[shape]\nradius = 2\n");
        write(dir.path(), "hija", "[meta]\nextends = \"base\"\n[shape]\nradius = 9\n");
        let cat = Catalog::new(vec![dir.path().to_path_buf()]);

        let base = cat.load("base").unwrap().skin;
        assert_eq!(base.colors.oscuro.accent, Rgba::hex(0xFF0000));
        // Lo que no se dice viene de Cristal, y la paleta clara sigue siendo la clara.
        assert_eq!(base.colors.oscuro.text, Skin::default().colors.oscuro.text);
        assert_eq!(base.colors.claro.tint, Skin::default().colors.claro.tint);

        let hija = cat.load("hija").unwrap();
        assert_eq!(hija.skin.colors.oscuro.accent, Rgba::hex(0xFF0000)); // heredado
        assert_eq!(hija.skin.shape.radius, 9); // propio
        assert_eq!(hija.skin.meta.name, "hija"); // el nombre no se hereda
        assert_eq!(hija.dir.as_deref(), Some(dir.path().join("hija").as_path()));
    }

    #[test]
    fn errors_say_where() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "rota", "[colors.oscuro]\naccent = \"#XYZ\"\n");
        write(dir.path(), "typo", "[shape]\nradio = 3\n");
        write(dir.path(), "sintaxis", "[shape\nradius = 3\n");
        write(dir.path(), "a", "[meta]\nextends = \"b\"\n");
        write(dir.path(), "b", "[meta]\nextends = \"a\"\n");
        let cat = Catalog::new(vec![dir.path().to_path_buf()]);

        let e = cat.load("rota").unwrap_err();
        assert!(e.contains("line 2"), "{e}");
        let e = cat.load("typo").unwrap_err();
        assert!(e.contains("radio") && e.contains("line 2"), "{e}");
        assert!(cat.load("sintaxis").unwrap_err().contains("line 1"));
        assert!(cat.load("a").unwrap_err().contains("bucle"));
        assert!(cat.load("../fuera").is_err());
        assert!(cat.load("no-existe").is_err());
    }

    #[test]
    fn disk_overrides_builtin_and_lists_extra() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "cristal", "[meta]\nname = \"Mi cristal\"\n");
        write(dir.path(), "zeta", "[meta]\nname = \"Zeta\"\n");
        let cat = Catalog::new(vec![dir.path().to_path_buf()]);
        assert_eq!(cat.load("cristal").unwrap().skin.meta.name, "Mi cristal");
        let list = cat.list();
        assert_eq!(list.len(), BUILTIN.len() + 1);
        assert_eq!(list[0].id, "cristal");
        assert_eq!(list.last().unwrap().id, "zeta");
    }
}
