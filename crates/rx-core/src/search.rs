//! Búsqueda: filtro instantáneo por nombre y búsqueda recursiva en paralelo.
//!
//! **Comparación de nombres**: sin distinguir mayúsculas ni tildes ("cancion"
//! encuentra "Canción"), con la misma regla que el orden natural (`sort::fold`), así
//! que la ñ sigue siendo distinta de la n.
//!
//! **Por qué no `jwalk`**: el plan lo proponía para recorridos recursivos, pero hoy
//! su propia ficha recomienda usar otro crate en su lugar. Un recorrido en paralelo
//! es poco código: varios hilos sacan carpetas de una cola común, las leen con
//! `read_dir` (que en Windows trae tamaño, fecha y atributos sin llamadas extra) y
//! meten las subcarpetas en la cola. Así no añadimos una dependencia.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::entry::{Entry, attr};
use crate::sort::fold;

/// Texto preparado para comparar (cada carácter "plegado"). Se calcula una vez por
/// búsqueda, no una vez por archivo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query(Vec<u32>);

impl Query {
    pub fn new(text: &str) -> Self {
        Self(text.trim().chars().map(fold).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// ¿Contiene `name` el texto buscado? Sin reservar memoria: comparamos en el sitio.
    pub fn matches(&self, name: &str) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let chars: Vec<u32> = name.chars().map(fold).collect();
        chars.windows(self.0.len()).any(|w| w == self.0.as_slice())
    }
}

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub show_hidden: bool,
    /// Hilos de lectura. Más de 4 rara vez ayuda: el disco es el cuello de botella.
    pub threads: usize,
    /// Cada cuánto enviar resultados (lotes) a la interfaz.
    pub batch_every: Duration,
}

impl Default for SearchOptions {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 4);
        Self { show_hidden: false, threads, batch_every: Duration::from_millis(100) }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchSummary {
    pub found: usize,
    pub folders_scanned: usize,
    /// Carpetas que no se pudieron leer (sin permiso, por ejemplo). Se saltan.
    pub unreadable: usize,
    pub cancelled: bool,
}

/// Busca `query` en `root` y todas sus subcarpetas.
///
/// Cada resultado es una [`Entry`] cuyo **nombre es la ruta relativa** a `root`
/// (por ejemplo `fotos\2024\playa.jpg`). Así la vista puede mostrarlo tal cual y
/// `root.join(nombre)` da la ruta completa, igual que en una carpeta normal: las
/// operaciones (abrir, copiar, arrastrar…) funcionan sin cambios.
///
/// No entra en enlaces simbólicos ni *junctions*, para no dar vueltas en círculo.
pub fn search(
    root: &Path,
    query: &Query,
    opts: &SearchOptions,
    cancelled: &(dyn Fn() -> bool + Sync),
    mut on_batch: impl FnMut(Vec<Entry>),
) -> SearchSummary {
    let (dir_tx, dir_rx) = unbounded::<PathBuf>();
    let (hit_tx, hit_rx) = unbounded::<Entry>();
    // Carpetas en cola o leyéndose. Cuando llega a 0, no queda trabajo.
    let pending = AtomicUsize::new(1);
    let scanned = AtomicUsize::new(0);
    let unreadable = AtomicUsize::new(0);
    let _ = dir_tx.send(root.to_path_buf());

    let mut summary = SearchSummary::default();
    std::thread::scope(|s| {
        for _ in 0..opts.threads.max(1) {
            let ctx = Walker {
                root,
                query,
                opts,
                cancelled,
                dir_tx: dir_tx.clone(),
                dir_rx: dir_rx.clone(),
                hit_tx: hit_tx.clone(),
                pending: &pending,
                scanned: &scanned,
                unreadable: &unreadable,
            };
            s.spawn(move || ctx.run());
        }
        // Cerramos nuestras copias: cuando los hilos terminen, `hit_rx` se desconecta.
        drop(hit_tx);
        drop(dir_tx);

        // Este hilo (el que llama) agrupa resultados en lotes.
        let mut batch = Vec::new();
        loop {
            match hit_rx.recv_timeout(opts.batch_every) {
                Ok(hit) => {
                    batch.push(hit);
                    if batch.len() < 4096 {
                        continue;
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
            if !batch.is_empty() {
                summary.found += batch.len();
                on_batch(std::mem::take(&mut batch));
            }
        }
        if !batch.is_empty() {
            summary.found += batch.len();
            on_batch(batch);
        }
    });
    summary.folders_scanned = scanned.into_inner();
    summary.unreadable = unreadable.into_inner();
    summary.cancelled = cancelled();
    summary
}

struct Walker<'a> {
    root: &'a Path,
    query: &'a Query,
    opts: &'a SearchOptions,
    cancelled: &'a (dyn Fn() -> bool + Sync),
    dir_tx: Sender<PathBuf>,
    dir_rx: Receiver<PathBuf>,
    hit_tx: Sender<Entry>,
    pending: &'a AtomicUsize,
    scanned: &'a AtomicUsize,
    unreadable: &'a AtomicUsize,
}

impl Walker<'_> {
    fn run(self) {
        loop {
            if self.pending.load(Ordering::SeqCst) == 0 || (self.cancelled)() {
                return;
            }
            // Espera corta: si la cola está vacía pero otro hilo aún lee una
            // carpeta, puede que meta subcarpetas enseguida.
            let Ok(dir) = self.dir_rx.recv_timeout(Duration::from_millis(20)) else { continue };
            self.scan(&dir);
            self.scanned.fetch_add(1, Ordering::Relaxed);
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn scan(&self, dir: &Path) {
        let Ok(read) = std::fs::read_dir(dir) else {
            self.unreadable.fetch_add(1, Ordering::Relaxed);
            return;
        };
        for item in read.flatten() {
            if (self.cancelled)() {
                return;
            }
            let Some(entry) = crate::listing::to_entry(&item) else { continue };
            if !self.opts.show_hidden && entry.attrs & attr::HIDDEN != 0 {
                continue;
            }
            let path = item.path();
            let is_link = entry.attrs & attr::REPARSE_POINT != 0;
            if entry.is_dir() && !is_link {
                // Sumamos ANTES de encolar: así el contador nunca llega a 0 por error.
                self.pending.fetch_add(1, Ordering::SeqCst);
                let _ = self.dir_tx.send(path.clone());
            }
            if self.query.matches(&entry.name) {
                let rel = path.strip_prefix(self.root).unwrap_or(&path).to_string_lossy().into_owned();
                let _ = self.hit_tx.send(Entry::new(rel, entry.size, entry.modified, entry.attrs));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_ignores_case_and_accents_but_not_enye() {
        let q = Query::new("cancion");
        assert!(q.matches("Mi CANCIÓN favorita.mp3"));
        assert!(!q.matches("canto.mp3"));
        assert!(!Query::new("nino").matches("niño"));
        assert!(Query::new("NIÑO").matches("el niño.txt"));
        assert!(Query::new("").matches("lo que sea"));
    }

    #[test]
    fn recursive_search_finds_nested_and_reports_relative_paths() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        std::fs::create_dir_all(r.join("a/b/c")).unwrap();
        std::fs::create_dir_all(r.join("informes")).unwrap();
        std::fs::write(r.join("a/b/c/Informe final.pdf"), b"x").unwrap();
        std::fs::write(r.join("a/otro.txt"), b"x").unwrap();
        std::fs::write(r.join("informe.txt"), b"x").unwrap();

        let mut found = Vec::new();
        let s = search(r, &Query::new("informe"), &SearchOptions::default(), &|| false, |b| {
            found.extend(b.into_iter().map(|e| e.name.to_string()))
        });
        found.sort();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(found, vec![format!("a{sep}b{sep}c{sep}Informe final.pdf"), "informe.txt".into(), "informes".into()]);
        assert_eq!(s.found, 3);
        assert_eq!(s.folders_scanned, 5);
        assert!(!s.cancelled);
    }

    #[test]
    fn search_can_be_cancelled() {
        let root = tempfile::tempdir().unwrap();
        for i in 0..50 {
            std::fs::create_dir_all(root.path().join(format!("d{i}/x"))).unwrap();
        }
        let s = search(root.path(), &Query::new("x"), &SearchOptions::default(), &|| true, |_| {});
        assert!(s.cancelled);
        assert_eq!(s.found, 0);
    }
}
