//! Navegación: dónde estamos, historial atrás/adelante y migas de pan.

use std::path::{Component, Path, PathBuf};

/// Un lugar que se puede mostrar. Además de carpetas reales hay dos "lugares
/// virtuales" que no existen en disco, como en el Explorador.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    /// Página de inicio: accesos rápidos.
    Home,
    /// "Este equipo": las unidades.
    ThisPc,
    /// Una carpeta del disco o de red.
    Path(PathBuf),
    /// Resultados de buscar `query` en `root` y sus subcarpetas.
    Search { root: PathBuf, query: String },
}

impl Location {
    /// La carpeta que contiene a esta. La raíz de una unidad sube a "Este equipo".
    pub fn parent(&self) -> Option<Location> {
        match self {
            Location::Home | Location::ThisPc => None,
            Location::Path(p) => Some(match p.parent() {
                Some(parent) => Location::Path(parent.to_path_buf()),
                None => Location::ThisPc,
            }),
            // "Subir" desde unos resultados vuelve a la carpeta donde se buscó.
            Location::Search { root, .. } => Some(Location::Path(root.clone())),
        }
    }

    /// Carpeta base de los nombres que se muestran: la propia carpeta, o la raíz de
    /// la búsqueda (allí los nombres son rutas relativas, ver `search::search`).
    pub fn dir(&self) -> Option<&Path> {
        match self {
            Location::Path(p) => Some(p),
            Location::Search { root, .. } => Some(root),
            _ => None,
        }
    }

    pub fn as_path(&self) -> Option<&Path> {
        match self {
            Location::Path(p) => Some(p),
            _ => None,
        }
    }
}

/// Historial como el de un navegador: una lista y un cursor.
///
/// Si vuelves atrás y luego navegas a otro sitio, lo que había "adelante" se
/// descarta. Limitamos el tamaño para que una sesión larga no acumule memoria.
#[derive(Debug, Clone)]
pub struct History {
    items: Vec<Location>,
    cursor: usize,
}

const HISTORY_LIMIT: usize = 200;

impl History {
    pub fn new(start: Location) -> Self {
        Self { items: vec![start], cursor: 0 }
    }

    pub fn current(&self) -> &Location {
        &self.items[self.cursor]
    }

    /// Navega a un sitio nuevo. No duplica si ya estás ahí.
    pub fn push(&mut self, loc: Location) {
        if *self.current() == loc {
            return;
        }
        self.items.truncate(self.cursor + 1);
        self.items.push(loc);
        if self.items.len() > HISTORY_LIMIT {
            self.items.remove(0);
        }
        self.cursor = self.items.len() - 1;
    }

    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_forward(&self) -> bool {
        self.cursor + 1 < self.items.len()
    }

    pub fn back(&mut self) -> Option<&Location> {
        if !self.can_back() {
            return None;
        }
        self.cursor -= 1;
        Some(self.current())
    }

    pub fn forward(&mut self) -> Option<&Location> {
        if !self.can_forward() {
            return None;
        }
        self.cursor += 1;
        Some(self.current())
    }
}

/// Un segmento de las migas de pan: el texto a mostrar y la ruta a la que lleva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: PathBuf,
}

/// Parte una ruta en migas de pan: `C:\Users\Ana` → `C:\`, `Users`, `Ana`.
///
/// `Path::components` ya entiende las rutas de Windows, incluidas las UNC
/// (`\\servidor\recurso`), que aparecen como un solo prefijo.
pub fn breadcrumbs(path: &Path) -> Vec<Crumb> {
    let mut crumbs = Vec::new();
    let mut acc = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => {
                acc.push(p.as_os_str());
                crumbs.push(Crumb {
                    label: p.as_os_str().to_string_lossy().into_owned(),
                    path: acc.clone(),
                });
            }
            Component::RootDir => {
                // `C:` + `\` = `C:\`. Actualizamos la miga anterior en vez de crear otra.
                acc.push(comp.as_os_str());
                if let Some(last) = crumbs.last_mut() {
                    last.path = acc.clone();
                } else {
                    crumbs.push(Crumb { label: "\\".into(), path: acc.clone() });
                }
            }
            Component::Normal(name) => {
                acc.push(name);
                crumbs.push(Crumb { label: name.to_string_lossy().into_owned(), path: acc.clone() });
            }
            Component::CurDir | Component::ParentDir => {}
        }
    }
    crumbs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_back_forward_and_truncate() {
        let a = Location::Path("C:\\a".into());
        let b = Location::Path("C:\\b".into());
        let c = Location::Path("C:\\c".into());
        let mut h = History::new(a.clone());
        h.push(b.clone());
        h.push(b.clone()); // duplicado: se ignora
        assert_eq!(h.back(), Some(&a));
        assert!(h.can_forward());
        h.push(c.clone()); // descarta "b" de adelante
        assert!(!h.can_forward());
        assert_eq!(h.back(), Some(&a));
        assert_eq!(h.forward(), Some(&c));
    }

    #[cfg(windows)]
    #[test]
    fn crumbs_for_drive_path() {
        let crumbs = breadcrumbs(Path::new(r"C:\Users\Ana"));
        let labels: Vec<_> = crumbs.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["C:", "Users", "Ana"]);
        assert_eq!(crumbs[0].path, PathBuf::from(r"C:\"));
        assert_eq!(crumbs[2].path, PathBuf::from(r"C:\Users\Ana"));
    }

    #[cfg(windows)]
    #[test]
    fn parent_of_drive_root_is_this_pc() {
        let root = Location::Path(r"C:\".into());
        assert_eq!(root.parent(), Some(Location::ThisPc));
        let sub = Location::Path(r"C:\Users".into());
        assert_eq!(sub.parent(), Some(Location::Path(r"C:\".into())));
    }
}
