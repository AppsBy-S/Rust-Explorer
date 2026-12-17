//! Operaciones de archivos: copiar, mover, renombrar, crear carpeta y borrar.
//!
//! ## Reglas de seguridad
//!
//! - **Nada se pierde sin querer.** Si al copiar o mover un archivo ya existe en el
//!   destino y el usuario elige "Reemplazar", el archivo antiguo va a la **papelera**,
//!   no se sobrescribe. Solo el borrado definitivo explícito (Mayús+Supr) borra de verdad.
//! - **Mover entre discos** = copiar y, solo si la copia salió bien, borrar el origen.
//!   Si algo falla a mitad, el origen sigue intacto.
//! - **No se puede meter una carpeta dentro de sí misma** (se comprueba antes de empezar).
//!
//! ## El "host"
//!
//! Este módulo no sabe nada de la interfaz ni de COM. Lo que necesita del exterior
//! (informar del progreso, preguntar qué hacer con un conflicto, mandar a la papelera,
//! copiar un archivo con la API más rápida de Windows) se lo pide a un [`OpHost`].
//! La app implementa el host con hilos y canales; los tests, con un host de juguete.
//! Es el patrón de "inyección de dependencias", sin ningún framework.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Copy,
    Move,
}

/// Qué hacer cuando el destino ya existe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    /// Mandar el existente a la papelera y poner el nuevo en su lugar.
    Replace,
    /// No copiar/mover este elemento.
    Skip,
    /// Conservar los dos: el nuevo se llama "nombre (2).ext".
    KeepBoth,
}

#[derive(Debug, Clone)]
pub struct Conflict {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub source_size: u64,
    pub dest_size: u64,
    pub source_modified: Option<std::time::SystemTime>,
    pub dest_modified: Option<std::time::SystemTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub current: PathBuf,
}

/// Lo que una operación necesita del mundo exterior. Ver la documentación del módulo.
pub trait OpHost {
    /// ¿Ha pedido el usuario cancelar? Se consulta a menudo, también dentro de un archivo grande.
    fn cancelled(&self) -> bool;

    /// Informa del progreso. Se llama muchas veces: debe ser barato.
    fn progress(&mut self, progress: &Progress);

    /// Pregunta qué hacer con un conflicto. Devuelve la elección y si se aplica a
    /// todos los conflictos siguientes de esta operación.
    fn conflict(&mut self, conflict: &Conflict) -> (ConflictChoice, bool);

    /// Manda rutas a la papelera de reciclaje.
    fn trash(&mut self, paths: &[PathBuf]) -> Result<(), String>;

    /// Copia un archivo llamando a `on_bytes(total_copiado)` según avanza. Si el
    /// usuario cancela a mitad, debe parar y devolver `ErrorKind::Interrupted`.
    /// La implementación por defecto es Rust puro; la app la sustituye por `CopyFileExW`.
    fn copy_file(&mut self, from: &Path, to: &Path, on_bytes: &mut dyn FnMut(u64)) -> io::Result<()> {
        // El cierre solo necesita leer `self` (para `cancelled`), y `copy_file_chunked`
        // no usa `self`: por eso el *borrow checker* lo acepta.
        let this = &*self;
        copy_file_chunked(from, to, &mut |n| {
            on_bytes(n);
            !this.cancelled()
        })
    }
}

/// Resultado de una transferencia.
#[derive(Debug, Default)]
pub struct TransferOutcome {
    /// Elementos de primer nivel que han quedado en el destino (para seleccionarlos).
    pub created: Vec<PathBuf>,
    /// Pares (origen, destino) de elementos movidos enteros: es lo que permite deshacer.
    pub moved: Vec<(PathBuf, PathBuf)>,
    pub skipped: usize,
    pub errors: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

/// Copia o mueve `sources` dentro de la carpeta `dest_dir`.
pub fn transfer(kind: TransferKind, sources: &[PathBuf], dest_dir: &Path, host: &mut dyn OpHost) -> TransferOutcome {
    let mut out = TransferOutcome::default();
    let mut progress = Progress::default();

    // 1. Contar archivos y bytes para que la barra de progreso sea real.
    for s in sources {
        if host.cancelled() {
            out.cancelled = true;
            return out;
        }
        let (files, bytes) = measure(s);
        progress.files_total += files;
        progress.bytes_total += bytes;
    }
    host.progress(&progress);

    let mut ctx = Ctx { host, progress, apply_all: None, out: &mut out };
    for src in sources {
        if ctx.host.cancelled() {
            ctx.out.cancelled = true;
            break;
        }
        let Some(name) = src.file_name() else {
            ctx.out.errors.push((src.clone(), "Ruta no válida".into()));
            continue;
        };
        if src.is_dir() && is_inside(dest_dir, src) {
            ctx.out.errors.push((src.clone(), "No se puede copiar ni mover una carpeta dentro de sí misma.".into()));
            continue;
        }
        let same_dir = src.parent().is_some_and(|p| same_path(p, dest_dir));
        let mut dest = dest_dir.join(name);
        if same_dir {
            match kind {
                // Mover a la misma carpeta no hace nada (como en Windows).
                TransferKind::Move => {
                    ctx.out.skipped += 1;
                    continue;
                }
                // Copiar en la misma carpeta crea "nombre - copia".
                TransferKind::Copy => dest = unique_path(dest_dir, &name.to_string_lossy(), NameStyle::Copy),
            }
        }
        match ctx.item(kind, src, &dest) {
            Ok(Some(final_dest)) => {
                if kind == TransferKind::Move && !final_dest.merged {
                    ctx.out.moved.push((src.clone(), final_dest.path.clone()));
                }
                ctx.out.created.push(final_dest.path);
            }
            Ok(None) => ctx.out.skipped += 1,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                ctx.out.cancelled = true;
                break;
            }
            Err(e) => ctx.out.errors.push((src.clone(), e.to_string())),
        }
    }
    out
}

struct Placed {
    path: PathBuf,
    /// La carpeta se fusionó con una existente: no se puede deshacer como un movimiento simple.
    merged: bool,
}

struct Ctx<'a> {
    host: &'a mut dyn OpHost,
    progress: Progress,
    apply_all: Option<ConflictChoice>,
    out: &'a mut TransferOutcome,
}

impl Ctx<'_> {
    /// Copia o mueve un elemento (archivo o carpeta) a exactamente `dest`.
    /// Devuelve dónde ha quedado, o `None` si se omitió.
    fn item(&mut self, kind: TransferKind, src: &Path, dest: &Path) -> io::Result<Option<Placed>> {
        let meta = fs::symlink_metadata(src)?;
        let mut dest = dest.to_path_buf();
        let mut merged = false;

        if dest.exists() {
            if meta.is_dir() && dest.is_dir() {
                // Carpeta sobre carpeta: se fusionan y los conflictos se deciden archivo a archivo.
                merged = true;
            } else {
                match self.ask(src, &dest, &meta) {
                    ConflictChoice::Skip => {
                        self.skip_counts(src);
                        return Ok(None);
                    }
                    ConflictChoice::KeepBoth => {
                        let parent = dest.parent().unwrap_or(Path::new("")).to_path_buf();
                        let name = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        dest = unique_path(&parent, &name, NameStyle::Numbered);
                    }
                    ConflictChoice::Replace => {
                        self.host.trash(std::slice::from_ref(&dest)).map_err(io::Error::other)?;
                    }
                }
            }
        }

        // Mover dentro del mismo disco: un simple "rename" del sistema, instantáneo
        // aunque la carpeta tenga miles de archivos (solo cambia una entrada del índice).
        if kind == TransferKind::Move && !merged && same_volume(src, &dest) && fs::rename(src, &dest).is_ok() {
            let (files, bytes) = measure(&dest);
            self.progress.files_done += files;
            self.progress.bytes_done += bytes;
            self.progress.current = dest.clone();
            self.host.progress(&self.progress);
            return Ok(Some(Placed { path: dest, merged }));
        }

        if meta.is_dir() {
            fs::create_dir_all(&dest)?;
            let mut children: Vec<PathBuf> = fs::read_dir(src)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
            children.sort();
            let mut all_ok = true;
            for child in children {
                if self.host.cancelled() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let child_dest = dest.join(child.file_name().unwrap_or_default());
                match self.item(kind, &child, &child_dest) {
                    Ok(Some(_)) => {}
                    Ok(None) => all_ok = false,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                    Err(e) => {
                        all_ok = false;
                        self.out.errors.push((child, e.to_string()));
                    }
                }
            }
            // Al mover, la carpeta de origen solo se quita si quedó vacía
            // (si algo se omitió o falló, se conserva con lo que no se movió).
            if kind == TransferKind::Move && all_ok {
                let _ = fs::remove_dir(src);
            }
        } else {
            self.progress.current = src.to_path_buf();
            let base = self.progress.bytes_done;
            let mut last = 0;
            let progress = &mut self.progress;
            let result = self.host.copy_file(src, &dest, &mut |copied| {
                last = copied;
                progress.bytes_done = base + copied;
            });
            if let Err(e) = result {
                // Si se canceló o falló a mitad, borramos la copia incompleta:
                // un archivo a medias en el destino sería peor que ninguno.
                let _ = fs::remove_file(&dest);
                return Err(e);
            }
            self.progress.bytes_done = base + last.max(meta.len());
            self.progress.files_done += 1;
            self.host.progress(&self.progress);
            if kind == TransferKind::Move {
                fs::remove_file(src)?;
            }
        }
        Ok(Some(Placed { path: dest, merged }))
    }

    fn ask(&mut self, src: &Path, dest: &Path, meta: &fs::Metadata) -> ConflictChoice {
        if let Some(choice) = self.apply_all {
            return choice;
        }
        let dmeta = fs::metadata(dest).ok();
        let conflict = Conflict {
            source: src.to_path_buf(),
            dest: dest.to_path_buf(),
            source_size: meta.len(),
            dest_size: dmeta.as_ref().map_or(0, |m| m.len()),
            source_modified: meta.modified().ok(),
            dest_modified: dmeta.and_then(|m| m.modified().ok()),
        };
        let (choice, all) = self.host.conflict(&conflict);
        if all {
            self.apply_all = Some(choice);
        }
        choice
    }

    fn skip_counts(&mut self, src: &Path) {
        let (files, bytes) = measure(src);
        self.progress.files_done += files;
        self.progress.bytes_done += bytes;
        self.host.progress(&self.progress);
    }
}

/// Copia por bloques de 1 MB, en Rust puro. Conserva la fecha de modificación.
pub fn copy_file_chunked(from: &Path, to: &Path, on_bytes: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let mut input = fs::File::open(from)?;
    let meta = input.metadata()?;
    let mut output = fs::File::create(to)?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        total += n as u64;
        if !on_bytes(total) {
            drop(output);
            let _ = fs::remove_file(to);
            return Err(io::ErrorKind::Interrupted.into());
        }
    }
    if let Ok(modified) = meta.modified() {
        let _ = output.set_modified(modified);
    }
    output.set_permissions(meta.permissions())?;
    Ok(())
}

/// Cuenta archivos y bytes de una ruta (recursivo para carpetas).
pub fn measure(path: &Path) -> (u64, u64) {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => {
            let mut files = 0;
            let mut bytes = 0;
            if let Ok(rd) = fs::read_dir(path) {
                for e in rd.flatten() {
                    let (f, b) = measure(&e.path());
                    files += f;
                    bytes += b;
                }
            }
            (files, bytes)
        }
        Ok(m) => (1, m.len()),
        Err(_) => (0, 0),
    }
}

// ---------------------------------------------------------------------------
// Renombrar, crear y borrar
// ---------------------------------------------------------------------------

/// Comprueba que un nombre es válido en Windows. Devuelve el motivo si no lo es.
pub fn validate_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("El nombre no puede estar vacío.".into());
    }
    if let Some(c) = name.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || (*c as u32) < 32) {
        return Err(format!("Un nombre de archivo no puede contener «{c}».\nNo se permiten: \\ / : * ? \" < > |"));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Un nombre no puede terminar en punto ni en espacio.".into());
    }
    // Nombres reservados desde la época de MS-DOS: "CON", "NUL", "COM1"… (con o sin extensión).
    let stem = trimmed.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        return Err(format!("«{trimmed}» es un nombre reservado por Windows."));
    }
    if name.chars().count() > 255 {
        return Err("El nombre es demasiado largo (máximo 255 caracteres).".into());
    }
    Ok(())
}

/// Renombra `path` a `new_name` (en la misma carpeta). Devuelve la nueva ruta.
///
/// No sobrescribe nunca: si ya existe otro elemento con ese nombre, da error.
/// Cambiar solo mayúsculas/minúsculas ("foto.JPG" → "foto.jpg") sí se permite.
pub fn rename(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    validate_name(new_name).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "ruta sin carpeta"))?;
    let target = parent.join(new_name);
    let only_case = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_lowercase() == new_name.to_lowercase());
    if target.exists() && !only_case {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("Ya existe «{new_name}» en esta carpeta.")));
    }
    fs::rename(path, &target)?;
    Ok(target)
}

/// Crea una carpeta nueva con un nombre libre ("Nueva carpeta", "Nueva carpeta (2)"…).
pub fn create_folder(dir: &Path, base: &str) -> io::Result<PathBuf> {
    let path = unique_path(dir, base, NameStyle::Numbered);
    fs::create_dir(&path)?;
    Ok(path)
}

/// Borra para siempre (sin papelera). Solo se usa tras una confirmación explícita.
pub fn delete_permanently(paths: &[PathBuf], host: &mut dyn OpHost) -> TransferOutcome {
    let mut out = TransferOutcome::default();
    let mut progress = Progress { files_total: paths.len() as u64, ..Default::default() };
    for p in paths {
        if host.cancelled() {
            out.cancelled = true;
            break;
        }
        progress.current = p.clone();
        host.progress(&progress);
        let result = match fs::symlink_metadata(p) {
            // `remove_dir_all` no sigue enlaces simbólicos: borra el enlace, no su destino.
            Ok(m) if m.is_dir() => fs::remove_dir_all(p),
            Ok(_) => fs::remove_file(p),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            out.errors.push((p.clone(), e.to_string()));
        }
        progress.files_done += 1;
        host.progress(&progress);
    }
    out
}

// ---------------------------------------------------------------------------
// Nombres libres y utilidades de rutas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameStyle {
    /// "foto (2).jpg", "foto (3).jpg"…
    Numbered,
    /// "foto - copia.jpg", "foto - copia (2).jpg"… (como el Explorador al duplicar).
    Copy,
}

/// Devuelve una ruta dentro de `dir` que no existe todavía, basada en `name`.
pub fn unique_path(dir: &Path, name: &str, style: NameStyle) -> PathBuf {
    let candidate = dir.join(name);
    if style == NameStyle::Numbered && !candidate.exists() {
        return candidate;
    }
    // Separamos "foto" y ".jpg". Las carpetas y los nombres sin punto no tienen extensión.
    let is_dir = candidate.is_dir();
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let make = |n: u32| -> String {
        match (style, n) {
            (NameStyle::Numbered, n) => format!("{stem} ({n}){ext}"),
            (NameStyle::Copy, 1) => format!("{stem} - copia{ext}"),
            (NameStyle::Copy, n) => format!("{stem} - copia ({n}){ext}"),
        }
    };
    let start = if style == NameStyle::Copy { 1 } else { 2 };
    (start..)
        .map(|n| dir.join(make(n)))
        .find(|p| !p.exists())
        .expect("siempre hay algún número libre")
}

/// ¿Está `inner` dentro de `outer` (o es la misma ruta)? Sin distinguir mayúsculas, como NTFS.
pub fn is_inside(inner: &Path, outer: &Path) -> bool {
    let a: Vec<String> = norm_components(inner);
    let b: Vec<String> = norm_components(outer);
    a.len() >= b.len() && a[..b.len()] == b[..]
}

fn same_path(a: &Path, b: &Path) -> bool {
    norm_components(a) == norm_components(b)
}

fn norm_components(p: &Path) -> Vec<String> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// ¿Están en la misma unidad? Entonces mover es un simple renombrado.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    root(a) == root(b)
}
