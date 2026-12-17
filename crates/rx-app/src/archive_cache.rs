//! Copias temporales para **ver** el contenido de un archivo comprimido.
//!
//! Al abrir un RAR/ZIP/7z con doble clic, se extrae en
//! `%TEMP%\Rust Explorer\comprimidos\<nombre>-<huella>` y se navega ahí: así se
//! puede mirar, previsualizar y copiar lo que hay dentro con todas las funciones
//! normales, sin código nuevo para "carpetas virtuales". La huella depende de la
//! ruta, el tamaño y la fecha del archivo: si no ha cambiado, la segunda vez se
//! abre al instante.
//!
//! Son copias **nuestras** en la carpeta temporal, no archivos del usuario, así que
//! se borran directamente (sin papelera) cuando tienen más de un día. Lo que se
//! cambie dentro no se guarda en el comprimido: lo dice un aviso encima de la lista.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Extensiones que se abren dentro de la app con doble clic (las demás de
/// `rx_core::archive::EXTENSIONS`, como ISO o JAR, se abren con su programa).
const BROWSE: &[&str] = &["rar", "zip", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "cab"];

pub fn opens_inside(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| BROWSE.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

pub fn root() -> PathBuf {
    std::env::temp_dir().join("Rust Explorer").join("comprimidos")
}

/// Carpeta temporal para `archive`.
pub fn dir_for(archive: &Path) -> PathBuf {
    let meta = std::fs::metadata(archive).ok();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    archive.hash(&mut h);
    meta.as_ref().map(|m| m.len()).hash(&mut h);
    meta.and_then(|m| m.modified().ok()).hash(&mut h);
    let stem = archive.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Nombre corto: las rutas largas de Windows dan problemas con muchas carpetas dentro.
    let stem: String = stem.chars().take(40).collect();
    root().join(format!("{stem}-{:016x}", h.finish()))
}

/// Archivo que marca que la copia terminó bien (va junto a la carpeta, no dentro,
/// para que no aparezca en la lista).
pub fn done_marker(dir: &Path) -> PathBuf {
    dir.with_extension("listo")
}

pub fn is_ready(dir: &Path) -> bool {
    done_marker(dir).is_file() && dir.is_dir()
}

/// Borra las copias de más de un día. Se llama en un hilo aparte al arrancar.
pub fn clean_old() {
    let Ok(read) = std::fs::read_dir(root()) else { return };
    let limit = Duration::from_secs(24 * 3600);
    for e in read.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
        if old.is_some_and(|age| age > limit) {
            let p = e.path();
            // Solo dentro de nuestra carpeta temporal (comprobado por si acaso).
            if p.starts_with(root()) {
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        }
    }
}
