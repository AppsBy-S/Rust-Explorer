//! Cola de operaciones en segundo plano.
//!
//! Hay **dos carriles** (dos hilos), cada uno procesa sus trabajos en orden:
//!
//! - **largo**: copiar, mover, papelera y borrado definitivo. Pueden tardar minutos.
//! - **rápido**: renombrar, crear carpeta y deshacer. Tardan milisegundos, así que
//!   no deben esperar detrás de una copia de 10 GB.
//!
//! Los trabajos hablan con la interfaz por el mismo canal de eventos que el resto
//! de hilos. Cuando una copia encuentra un conflicto, el hilo envía la pregunta
//! junto con un canal de respuesta y **espera** (el hilo de fondo, no la interfaz)
//! hasta que el usuario elige en el diálogo.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use egui::Context;
use rx_core::ops::{self, Conflict, ConflictChoice, OpHost, Progress, TransferKind};
use rx_core::undo::{self, UndoRecord};

use crate::workers::Event;

#[derive(Debug, Clone)]
pub enum JobKind {
    Transfer { kind: TransferKind, sources: Vec<PathBuf>, dest: PathBuf },
    Recycle { paths: Vec<PathBuf> },
    DeletePermanently { paths: Vec<PathBuf> },
    Rename { path: PathBuf, new_name: String },
    CreateFolder { dir: PathBuf },
    Undo(UndoRecord),
    /// Extraer `archive` en la carpeta nueva `dest`. Con `browse`, es la copia
    /// temporal para ver el contenido (ver `archive_cache`).
    Extract { archive: PathBuf, dest: PathBuf, browse: bool },
    CompressZip { dir: PathBuf, names: Vec<String>, dest: PathBuf },
}

impl JobKind {
    fn is_quick(&self) -> bool {
        matches!(self, JobKind::Rename { .. } | JobKind::CreateFolder { .. } | JobKind::Undo(_))
    }

    pub fn title(&self) -> String {
        let n = |v: &Vec<PathBuf>| {
            if v.len() == 1 {
                format!("«{}»", v[0].file_name().unwrap_or_default().to_string_lossy())
            } else {
                format!("{} elementos", v.len())
            }
        };
        match self {
            JobKind::Transfer { kind: TransferKind::Copy, sources, .. } => format!("Copiando {}", n(sources)),
            JobKind::Transfer { kind: TransferKind::Move, sources, .. } => format!("Moviendo {}", n(sources)),
            JobKind::Recycle { paths } => format!("Enviando {} a la papelera", n(paths)),
            JobKind::DeletePermanently { paths } => format!("Eliminando {} definitivamente", n(paths)),
            JobKind::Rename { new_name, .. } => format!("Renombrando a «{new_name}»"),
            JobKind::CreateFolder { .. } => "Creando carpeta".into(),
            JobKind::Undo(r) => format!("Deshaciendo: {}", r.describe()),
            JobKind::Extract { archive, browse, .. } => {
                let name = archive.file_name().unwrap_or_default().to_string_lossy();
                if *browse { format!("Abriendo «{name}»") } else { format!("Extrayendo «{name}»") }
            }
            JobKind::CompressZip { dest, .. } => {
                format!("Comprimiendo en «{}»", dest.file_name().unwrap_or_default().to_string_lossy())
            }
        }
    }
}

/// Lo que un trabajo deja al terminar, para que la interfaz actualice la vista.
#[derive(Debug, Default)]
pub struct JobResult {
    /// Elementos a seleccionar tras recargar (lo pegado, lo renombrado…).
    pub select: Vec<PathBuf>,
    /// Si es `Some`, empezar a renombrar este elemento (tras "Nueva carpeta").
    pub start_rename: Option<PathBuf>,
    /// Registro para Ctrl+Z.
    pub undo: Option<UndoRecord>,
    pub errors: Vec<String>,
    pub cancelled: bool,
    /// Resumen corto para la barra de estado ("3 elementos copiados").
    pub summary: Option<String>,
    /// Contenido de un comprimido listo para verse: (archivo, carpeta temporal).
    pub browse: Option<(PathBuf, PathBuf)>,
}

/// Estado visible de un trabajo (el panel de progreso lo dibuja).
pub struct JobView {
    pub id: u64,
    pub title: String,
    pub progress: Progress,
    pub started: bool,
    pub cancel: Arc<AtomicBool>,
}

struct Job {
    id: u64,
    kind: JobKind,
    cancel: Arc<AtomicBool>,
}

pub struct Jobs {
    long_tx: Sender<Job>,
    quick_tx: Sender<Job>,
    next_id: AtomicU64,
    pub views: Vec<JobView>,
}

impl Jobs {
    pub fn new(ctx: Context, events: Sender<Event>) -> Self {
        let (long_tx, long_rx) = unbounded();
        let (quick_tx, quick_rx) = unbounded();
        spawn_lane("ops-largas", long_rx, ctx.clone(), events.clone());
        spawn_lane("ops-rapidas", quick_rx, ctx, events);
        Self { long_tx, quick_tx, next_id: AtomicU64::new(1), views: Vec::new() }
    }

    /// Encola un trabajo y devuelve su número.
    pub fn submit(&mut self, kind: JobKind) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        let quick = kind.is_quick();
        if !quick {
            self.views.push(JobView {
                id,
                title: kind.title(),
                progress: Progress::default(),
                started: false,
                cancel: Arc::clone(&cancel),
            });
        }
        let job = Job { id, kind, cancel };
        let _ = if quick { self.quick_tx.send(job) } else { self.long_tx.send(job) };
        id
    }

    pub fn on_progress(&mut self, id: u64, progress: Progress) {
        if let Some(v) = self.views.iter_mut().find(|v| v.id == id) {
            v.progress = progress;
            v.started = true;
        }
    }

    pub fn on_done(&mut self, id: u64) {
        self.views.retain(|v| v.id != id);
    }
}

fn spawn_lane(name: &str, rx: Receiver<Job>, ctx: Context, events: Sender<Event>) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            // La papelera usa COM: este hilo lo necesita inicializado.
            let _com = rx_win::ComGuard::new();
            for job in rx {
                let mut host = AppHost {
                    id: job.id,
                    cancel: Arc::clone(&job.cancel),
                    events: events.clone(),
                    ctx: ctx.clone(),
                    last_sent: None,
                    last: Progress::default(),
                };
                let result = if job.cancel.load(Ordering::Relaxed) {
                    JobResult { cancelled: true, ..Default::default() }
                } else {
                    run(job.kind, &mut host)
                };
                let _ = events.send(Event::JobDone { id: job.id, result });
                ctx.request_repaint();
            }
        })
        .expect("crear hilo de operaciones");
}

fn run(kind: JobKind, host: &mut AppHost) -> JobResult {
    let mut r = JobResult::default();
    match kind {
        JobKind::Transfer { kind, sources, dest } => {
            let out = ops::transfer(kind, &sources, &dest, host);
            let verb = if kind == TransferKind::Copy { "copiados" } else { "movidos" };
            r.summary = Some(format!("{} elementos {verb}", out.created.len()));
            r.select = out.created;
            if kind == TransferKind::Move {
                r.undo = Some(UndoRecord::Move { pairs: out.moved });
            }
            r.errors = out.errors.into_iter().map(|(p, e)| format!("{}: {e}", p.display())).collect();
            r.cancelled = out.cancelled;
        }
        JobKind::Recycle { paths } => {
            host.progress(&Progress { files_total: paths.len() as u64, ..Default::default() });
            match rx_win::fileops::recycle(&paths) {
                Ok(()) => r.summary = Some(format!("{} elementos enviados a la papelera", paths.len())),
                Err(e) => r.errors.push(e),
            }
        }
        JobKind::DeletePermanently { paths } => {
            let out = ops::delete_permanently(&paths, host);
            r.summary = Some(format!("{} elementos eliminados", paths.len() - out.errors.len()));
            r.errors = out.errors.into_iter().map(|(p, e)| format!("{}: {e}", p.display())).collect();
            r.cancelled = out.cancelled;
        }
        JobKind::Rename { path, new_name } => match ops::rename(&path, &new_name) {
            Ok(to) => {
                r.undo = Some(UndoRecord::Rename { from: path, to: to.clone() });
                r.select = vec![to];
            }
            Err(e) => r.errors.push(e.to_string()),
        },
        JobKind::CreateFolder { dir } => match ops::create_folder(&dir, "Nueva carpeta") {
            Ok(path) => {
                r.undo = Some(UndoRecord::CreateFolder { path: path.clone() });
                r.select = vec![path.clone()];
                r.start_rename = Some(path);
            }
            Err(e) => r.errors.push(format!("No se pudo crear la carpeta: {e}")),
        },
        JobKind::Undo(record) => match undo::undo(&record, host) {
            Ok(restored) => {
                r.summary = Some(format!("Deshecho: {}", record.describe()));
                r.select = restored;
            }
            Err(e) => r.errors.push(format!("No se pudo deshacer: {e}")),
        },
        JobKind::Extract { archive, dest, browse } => {
            let total = rx_core::archive::list(&archive).map(|l| l.len() as u64).unwrap_or(0);
            let mut progress = Progress { files_total: total, ..Default::default() };
            host.progress(&progress);
            let cancel = Arc::clone(&host.cancel);
            let result = rx_core::archive::extract(&archive, &dest, &|| cancel.load(Ordering::Relaxed), &mut |name| {
                progress.files_done += 1;
                progress.current = dest.join(name);
                host.progress(&progress);
            });
            match result {
                Ok(()) if browse => {
                    // Marca de "copia completa": así la próxima vez se abre al instante.
                    let _ = std::fs::write(crate::archive_cache::done_marker(&dest), b"");
                    r.browse = Some((archive, dest));
                }
                Ok(()) => {
                    r.summary = Some(format!("Extraído en «{}»", dest.file_name().unwrap_or_default().to_string_lossy()));
                    r.undo = Some(UndoRecord::CreateFolder { path: dest.clone() });
                    r.select = vec![dest];
                }
                Err(e) => {
                    // Lo extraído a medias: si era la copia temporal, se borra (es
                    // nuestra); si era una carpeta del usuario, va a la papelera.
                    if browse {
                        let _ = std::fs::remove_dir_all(&dest);
                    } else if dest.exists() {
                        let _ = rx_win::fileops::recycle(std::slice::from_ref(&dest));
                    }
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        r.cancelled = true;
                    } else {
                        r.errors.push(format!("{}: {e}", archive.display()));
                    }
                }
            }
        }
        JobKind::CompressZip { dir, names, dest } => {
            let mut progress = Progress::default();
            host.progress(&progress);
            let cancel = Arc::clone(&host.cancel);
            let result = rx_core::archive::create_zip(&dir, &names, &dest, &|| cancel.load(Ordering::Relaxed), &mut |name| {
                progress.files_done += 1;
                progress.current = dir.join(name);
                host.progress(&progress);
            });
            match result {
                Ok(()) => {
                    r.summary = Some(format!("Creado «{}»", dest.file_name().unwrap_or_default().to_string_lossy()));
                    r.select = vec![dest];
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => r.cancelled = true,
                Err(e) => r.errors.push(format!("No se pudo crear el ZIP: {e}")),
            }
        }
    }
    r
}

/// El "host" de las operaciones en la app: conecta el núcleo con la interfaz y Windows.
struct AppHost {
    id: u64,
    cancel: Arc<AtomicBool>,
    events: Sender<Event>,
    ctx: Context,
    last_sent: Option<Instant>,
    /// Último progreso recibido del núcleo; sirve de base durante la copia de un archivo grande.
    last: Progress,
}

impl OpHost for AppHost {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn progress(&mut self, progress: &Progress) {
        self.last = progress.clone();
        // Como mucho 20 actualizaciones por segundo: más no se aprecia y solo
        // despertaría a la interfaz para nada.
        let due = self.last_sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(50));
        let finished = progress.files_total > 0 && progress.files_done == progress.files_total;
        if due || finished {
            self.last_sent = Some(Instant::now());
            let _ = self.events.send(Event::JobProgress { id: self.id, progress: progress.clone() });
            self.ctx.request_repaint();
        }
    }

    fn conflict(&mut self, conflict: &Conflict) -> (ConflictChoice, bool) {
        let (reply_tx, reply_rx) = bounded(1);
        let _ = self.events.send(Event::JobConflict { id: self.id, conflict: conflict.clone(), reply: reply_tx });
        self.ctx.request_repaint();
        // Esperamos la respuesta, pero comprobando la cancelación cada 100 ms para
        // que "Cancelar" funcione también con el diálogo abierto.
        loop {
            match reply_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(answer) => return answer,
                Err(_) if self.cancelled() => return (ConflictChoice::Skip, true),
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return (ConflictChoice::Skip, true),
                Err(_) => {}
            }
        }
    }

    fn trash(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        rx_win::fileops::recycle(paths)
    }

    fn copy_file(&mut self, from: &std::path::Path, to: &std::path::Path, on_bytes: &mut dyn FnMut(u64)) -> std::io::Result<()> {
        // El núcleo solo informa entre archivos. Para que la barra avance también
        // dentro de un archivo enorme, enviamos aquí progreso intermedio.
        let cancel = Arc::clone(&self.cancel);
        let mut base = self.last.clone();
        base.current = from.to_path_buf();
        let start = base.bytes_done;
        let (events, ctx, id) = (self.events.clone(), self.ctx.clone(), self.id);
        let mut last_sent = Instant::now();
        rx_win::fileops::copy_file(from, to, &mut |n| {
            on_bytes(n);
            if last_sent.elapsed() >= Duration::from_millis(50) {
                last_sent = Instant::now();
                base.bytes_done = start + n;
                let _ = events.send(Event::JobProgress { id, progress: base.clone() });
                ctx.request_repaint();
            }
            !cancel.load(Ordering::Relaxed)
        })
    }
}
