//! Trabajo en segundo plano. **Regla de oro: el hilo de la interfaz nunca toca el disco.**
//!
//! Cada tarea corre en su propio hilo y devuelve resultados por un canal
//! (`crossbeam_channel`). Después de enviar, llama a `ctx.request_repaint()`
//! para despertar a la interfaz, que en reposo está dormida y no gasta CPU.
//!
//! Crear un hilo cuesta unas decenas de microsegundos; para tareas que duran
//! milisegundos o segundos (listar una carpeta, abrir un archivo) es despreciable
//! y mucho más simple que un *pool* de hilos o un runtime asíncrono.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::Context;
use rx_core::{Entry, ListOptions, ListSummary};
use rx_core::ops::{Conflict, ConflictChoice, Progress};
use rx_win::DriveInfo;

use crate::jobs::JobResult;

/// Lo que los hilos de fondo cuentan a la interfaz.
pub enum Event {
    /// Un lote de entradas de la carpeta de la generación `generation`.
    Batch { generation: u64, entries: Vec<Entry> },
    /// La carpeta ha terminado de listarse.
    Done { generation: u64, summary: ListSummary, elapsed: Duration },
    /// No se pudo abrir la carpeta.
    Failed { generation: u64, error: String },
    /// Nombres de tipo ("Documento de texto") por extensión en minúsculas
    /// (`None` = carpeta).
    TypeName { ext: Option<String>, name: String },
    Drives(Vec<DriveInfo>),
    /// Mensaje para mostrar al usuario (por ejemplo, un archivo que no se abrió).
    Notice(String),
    /// Progreso de una operación de archivos (ver `jobs.rs`).
    JobProgress { id: u64, progress: Progress },
    /// Una operación pregunta qué hacer con un conflicto y espera la respuesta en `reply`.
    JobConflict { id: u64, conflict: Conflict, reply: Sender<(ConflictChoice, bool)> },
    JobDone { id: u64, result: JobResult },
    /// Terminó un arrastre de archivos hacia otra app.
    DragOutDone(Result<rx_win::dragdrop::DragResult, String>),
}

/// Peticiones al hilo del shell (vive mientras vive la app).
enum ShellRequest {
    TypeName(Option<String>),
}

pub struct Workers {
    ctx: Context,
    tx: Sender<Event>,
    pub rx: Receiver<Event>,
    shell_tx: Sender<ShellRequest>,
    /// Extensiones ya pedidas, para no pedir la misma dos veces.
    requested_types: HashSet<Option<String>>,
    /// La generación de listado más reciente. Ver [`Workers::list`].
    latest_gen: Arc<AtomicU64>,
}

impl Workers {
    pub fn new(ctx: Context) -> Self {
        let (tx, rx) = unbounded();
        let (shell_tx, shell_rx) = unbounded::<ShellRequest>();

        // Hilo del shell: consulta nombres de tipo al registro. Uno solo y de larga
        // vida porque necesita COM inicializado y las peticiones son muy rápidas.
        {
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name("shell".into())
                .spawn(move || {
                    let _com = rx_win::ComGuard::new();
                    for req in shell_rx {
                        match req {
                            ShellRequest::TypeName(ext) => {
                                let name = rx_win::type_name(ext.as_deref()).unwrap_or_else(|| {
                                    fallback_type_name(ext.as_deref())
                                });
                                let _ = tx.send(Event::TypeName { ext, name });
                                ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("crear hilo del shell");
        }

        Self {
            ctx,
            tx,
            rx,
            shell_tx,
            requested_types: HashSet::new(),
            latest_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Empieza a listar `path` y devuelve su número de generación.
    ///
    /// **Generaciones**: cada listado nuevo incrementa un contador compartido. El
    /// hilo de fondo comprueba entre entradas si su número sigue siendo el último;
    /// si el usuario ya navegó a otra carpeta, se detiene solo. La interfaz también
    /// descarta cualquier lote con una generación antigua. Así "cancelar" no
    /// necesita bloqueos ni matar hilos.
    pub fn list(&mut self, path: PathBuf, opts: ListOptions) -> u64 {
        let generation = self.latest_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let latest = Arc::clone(&self.latest_gen);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::Builder::new()
            .name(format!("list-{generation}"))
            .spawn(move || {
                let started = Instant::now();
                let cancelled = || latest.load(Ordering::Relaxed) != generation;
                let result = rx_core::list_dir(&path, &opts, &cancelled, |entries| {
                    let _ = tx.send(Event::Batch { generation, entries });
                    ctx.request_repaint();
                });
                let event = match result {
                    Ok(summary) => Event::Done { generation, summary, elapsed: started.elapsed() },
                    Err(e) => Event::Failed { generation, error: describe_io_error(&e) },
                };
                let _ = tx.send(event);
                ctx.request_repaint();
            })
            .expect("crear hilo de listado");
        generation
    }

    /// Un emisor del canal de eventos, para otros módulos (la cola de operaciones).
    pub fn sender(&self) -> Sender<Event> {
        self.tx.clone()
    }

    /// Arrastra archivos hacia otra app en un hilo propio (la llamada de Windows
    /// no vuelve hasta que se suelta el ratón).
    pub fn drag_out(&self, paths: Vec<PathBuf>) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::Builder::new()
            .name("drag-out".into())
            .spawn(move || {
                let _ = tx.send(Event::DragOutDone(rx_win::dragdrop::drag_files_out(&paths)));
                ctx.request_repaint();
            })
            .expect("crear hilo de arrastre");
    }

    /// Pide el nombre de tipo de una extensión (una sola vez por extensión).
    pub fn request_type_name(&mut self, ext: Option<String>) {
        if self.requested_types.insert(ext.clone()) {
            let _ = self.shell_tx.send(ShellRequest::TypeName(ext));
        }
    }

    /// Enumera las unidades (puede tardar con unidades de red o DVD vacíos).
    pub fn refresh_drives(&self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::Builder::new()
            .name("drives".into())
            .spawn(move || {
                let _ = tx.send(Event::Drives(rx_win::list_drives()));
                ctx.request_repaint();
            })
            .expect("crear hilo de unidades");
    }

    /// Abre un archivo con su programa predeterminado, sin bloquear la interfaz.
    pub fn open_file(&self, path: PathBuf) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::Builder::new()
            .name("open".into())
            .spawn(move || {
                let _com = rx_win::ComGuard::new();
                if let Err(e) = rx_win::open_default(&path) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    let _ = tx.send(Event::Notice(format!("{}: {e}", name.unwrap_or_default())));
                    ctx.request_repaint();
                }
            })
            .expect("crear hilo para abrir");
    }
}

fn fallback_type_name(ext: Option<&str>) -> String {
    match ext {
        Some(ext) => format!("Archivo {}", ext.to_uppercase()),
        None => "Carpeta de archivos".into(),
    }
}

fn describe_io_error(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "La carpeta no existe.".into(),
        std::io::ErrorKind::PermissionDenied => "No tienes permiso para abrir esta carpeta.".into(),
        _ => format!("No se pudo abrir la carpeta: {e}"),
    }
}
