//! Listado de una carpeta en *streaming*.
//!
//! **Por qué `std::fs::read_dir` y no `jwalk`**: `jwalk` reparte un recorrido
//! *recursivo* entre hilos. Para una sola carpeta no gana nada: Windows entrega las
//! entradas de una carpeta de forma secuencial (`FindFirstFileW`/`FindNextFileW`).
//! Además, en Windows `read_dir` ya recibe tamaño, fechas y atributos en esa misma
//! llamada, y `DirEntry::metadata()` los devuelve **sin otra llamada al sistema**.
//! Es decir: una carpeta de 50.000 archivos se lee con muy pocas llamadas al kernel.
//!
//! **Streaming**: en vez de esperar a tener toda la carpeta, enviamos lotes. El
//! primer lote es pequeño para que la ventana muestre algo cuanto antes; los
//! siguientes son grandes para no despertar a la interfaz miles de veces.

use std::io;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use crate::entry::{Entry, attr};

#[derive(Debug, Clone)]
pub struct ListOptions {
    /// Mostrar archivos ocultos. El Explorador los oculta por defecto.
    pub show_hidden: bool,
    /// Tamaño del primer lote (pequeño: primera pintura rápida).
    pub first_batch: usize,
    /// Tamaño de los lotes siguientes.
    pub batch: usize,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self { show_hidden: false, first_batch: 256, batch: 4096 }
    }
}

/// Resumen al terminar el listado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListSummary {
    /// Entradas enviadas (ya filtradas).
    pub total: usize,
    /// Entradas ocultas que se han omitido.
    pub hidden_skipped: usize,
    /// Entradas que no se han podido leer (por ejemplo, borradas durante el listado).
    pub errors: usize,
    /// `true` si se paró antes de terminar porque `cancelled()` devolvió `true`.
    pub cancelled: bool,
}

/// Lista `path` y llama a `on_batch` con cada lote de entradas.
///
/// `cancelled` se consulta entre entradas: si el usuario navega a otra carpeta,
/// el hilo de fondo deja de trabajar enseguida en vez de terminar una carpeta que
/// ya nadie mira. Es una función (y no un `AtomicBool`) para que quien llama decida
/// cómo cancelar; en la app se compara un número de generación.
///
/// Devuelve error solo si la carpeta en sí no se puede abrir (no existe, sin permiso…).
pub fn list_dir(
    path: &Path,
    opts: &ListOptions,
    cancelled: &dyn Fn() -> bool,
    mut on_batch: impl FnMut(Vec<Entry>),
) -> io::Result<ListSummary> {
    let mut summary = ListSummary::default();
    let mut batch_size = opts.first_batch.max(1);
    let mut batch = Vec::with_capacity(batch_size);

    for dir_entry in std::fs::read_dir(path)? {
        if cancelled() {
            summary.cancelled = true;
            return Ok(summary);
        }
        let Some(entry) = dir_entry.ok().and_then(|d| to_entry(&d)) else {
            summary.errors += 1;
            continue;
        };
        if !opts.show_hidden && entry.attrs & attr::HIDDEN != 0 {
            summary.hidden_skipped += 1;
            continue;
        }
        batch.push(entry);
        if batch.len() >= batch_size {
            summary.total += batch.len();
            on_batch(std::mem::take(&mut batch));
            batch_size = opts.batch.max(1);
            batch.reserve(batch_size);
        }
    }
    if !batch.is_empty() {
        summary.total += batch.len();
        on_batch(batch);
    }
    Ok(summary)
}

/// Lee una carpeta entera de golpe. Útil en tests y herramientas.
pub fn list_dir_all(path: &Path, opts: &ListOptions) -> io::Result<(Vec<Entry>, ListSummary)> {
    let mut all = Vec::new();
    let summary = list_dir(path, opts, &|| false, |b| all.extend(b))?;
    Ok((all, summary))
}

#[cfg(windows)]
pub(crate) fn to_entry(d: &std::fs::DirEntry) -> Option<Entry> {
    // En Windows esto NO toca el disco: los datos vienen del propio FindNextFileW.
    let meta = d.metadata().ok()?;
    // Nombres que no son Unicode válido (posibles en NTFS) se muestran con el
    // carácter de reemplazo; no los descartamos para que el usuario los vea.
    let name = d.file_name().to_string_lossy().into_owned();
    let attrs = meta.file_attributes();
    let size = if attrs & attr::DIRECTORY != 0 { 0 } else { meta.file_size() };
    Some(Entry::new(name, size, meta.last_write_time(), attrs))
}

#[cfg(not(windows))]
pub(crate) fn to_entry(d: &std::fs::DirEntry) -> Option<Entry> {
    // Rust Explorer es solo para Windows; esto existe para que el núcleo compile
    // (y sus tests pasen) en otros sistemas si algún día hace falta.
    let meta = d.metadata().ok()?;
    let name = d.file_name().to_string_lossy().into_owned();
    let attrs = if meta.is_dir() { attr::DIRECTORY } else { 0 };
    Some(Entry::new(name, meta.len(), 0, attrs))
}
