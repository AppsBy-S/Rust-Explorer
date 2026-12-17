//! Una entrada de carpeta (archivo o subcarpeta) en forma compacta.
//!
//! Con 50.000 archivos, cada byte por entrada cuenta: 50.000 × 40 bytes ≈ 2 MB,
//! mientras que guardar `PathBuf` completos y `Metadata` costaría varias veces más.
//! Por eso guardamos solo el nombre (no la ruta entera, que ya conoce la carpeta)
//! y los números en crudo tal como los da Windows. Formatearlos (fechas, tamaños)
//! se hace solo para las filas visibles, al dibujar.

/// Atributos de archivo de Windows que nos interesan (valores de `FILE_ATTRIBUTE_*`).
pub mod attr {
    pub const READONLY: u32 = 0x1;
    pub const HIDDEN: u32 = 0x2;
    pub const SYSTEM: u32 = 0x4;
    pub const DIRECTORY: u32 = 0x10;
    /// Enlace simbólico o *junction*: lo tratamos como carpeta si además tiene DIRECTORY.
    pub const REPARSE_POINT: u32 = 0x400;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Solo el nombre del archivo. `Box<str>` ocupa 16 bytes frente a 24 de `String`
    /// porque no necesita guardar capacidad sobrante: el nombre ya no va a crecer.
    pub name: Box<str>,
    /// Tamaño en bytes (0 para carpetas).
    pub size: u64,
    /// Fecha de modificación como FILETIME de Windows: intervalos de 100 ns desde 1601.
    /// La guardamos tal cual para no convertirla 50.000 veces; se convierte al dibujar.
    pub modified: u64,
    /// Atributos `FILE_ATTRIBUTE_*` (ver [`attr`]).
    pub attrs: u32,
    /// Familia del archivo, calculada una vez a partir de la extensión.
    pub kind: FileKind,
}

impl Entry {
    pub fn new(name: impl Into<Box<str>>, size: u64, modified: u64, attrs: u32) -> Self {
        let name = name.into();
        let is_dir = attrs & attr::DIRECTORY != 0;
        let kind = if is_dir { FileKind::Folder } else { FileKind::from_name(&name) };
        Self { name, size, modified, attrs, kind }
    }

    pub fn is_dir(&self) -> bool {
        self.attrs & attr::DIRECTORY != 0
    }

    pub fn is_hidden(&self) -> bool {
        self.attrs & attr::HIDDEN != 0
    }

    /// Extensión sin el punto, o `None` para carpetas y nombres sin extensión.
    /// Un nombre como `.gitignore` no tiene extensión según Windows… salvo que sí:
    /// el Explorador lo muestra como "Archivo GITIGNORE", así que hacemos lo mismo.
    pub fn extension(&self) -> Option<&str> {
        if self.is_dir() {
            return None;
        }
        extension_of(&self.name)
    }
}

pub(crate) fn extension_of(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    let ext = &name[dot + 1..];
    if ext.is_empty() { None } else { Some(ext) }
}

/// Familia de archivo: decide el icono y su color en la skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Code,
    Document,
    Spreadsheet,
    Presentation,
    Pdf,
    Text,
    Archive,
    Executable,
    Shortcut,
    Generic,
}

impl FileKind {
    pub const ALL: [FileKind; 14] = [
        FileKind::Folder,
        FileKind::Image,
        FileKind::Video,
        FileKind::Audio,
        FileKind::Code,
        FileKind::Document,
        FileKind::Spreadsheet,
        FileKind::Presentation,
        FileKind::Pdf,
        FileKind::Text,
        FileKind::Archive,
        FileKind::Executable,
        FileKind::Shortcut,
        FileKind::Generic,
    ];

    pub fn from_name(name: &str) -> Self {
        match extension_of(name) {
            Some(ext) => Self::from_extension(ext),
            None => FileKind::Generic,
        }
    }

    /// Tabla de extensiones → familia. Es un `match` sobre la extensión en minúsculas:
    /// el compilador lo convierte en comparaciones rápidas, sin `HashMap` ni memoria extra.
    pub fn from_extension(ext: &str) -> Self {
        // La mayoría de extensiones caben en 8 bytes; evitamos reservar memoria
        // convirtiendo a minúsculas en un búfer de la pila.
        let mut buf = [0u8; 8];
        if ext.len() > buf.len() || !ext.is_ascii() {
            return FileKind::Generic;
        }
        let lower = &mut buf[..ext.len()];
        lower.copy_from_slice(ext.as_bytes());
        lower.make_ascii_lowercase();
        match &*lower {
            b"png" | b"jpg" | b"jpeg" | b"gif" | b"bmp" | b"webp" | b"svg" | b"ico" | b"tif"
            | b"tiff" | b"heic" | b"avif" | b"raw" | b"psd" => FileKind::Image,
            b"mp4" | b"mkv" | b"avi" | b"mov" | b"wmv" | b"webm" | b"m4v" | b"flv" => {
                FileKind::Video
            }
            b"mp3" | b"wav" | b"flac" | b"ogg" | b"m4a" | b"aac" | b"wma" | b"opus" => {
                FileKind::Audio
            }
            b"rs" | b"c" | b"h" | b"cpp" | b"hpp" | b"cs" | b"java" | b"kt" | b"py" | b"js"
            | b"ts" | b"tsx" | b"jsx" | b"go" | b"rb" | b"php" | b"swift" | b"lua" | b"sh"
            | b"ps1" | b"bat" | b"cmd" | b"html" | b"htm" | b"css" | b"scss" | b"json"
            | b"toml" | b"yaml" | b"yml" | b"xml" | b"sql" | b"vue" | b"svelte" | b"zig" => {
                FileKind::Code
            }
            b"doc" | b"docx" | b"odt" | b"rtf" | b"pages" => FileKind::Document,
            b"xls" | b"xlsx" | b"ods" | b"csv" | b"tsv" => FileKind::Spreadsheet,
            b"ppt" | b"pptx" | b"odp" | b"key" => FileKind::Presentation,
            b"pdf" => FileKind::Pdf,
            b"txt" | b"md" | b"log" | b"ini" | b"cfg" | b"nfo" => FileKind::Text,
            b"zip" | b"rar" | b"7z" | b"tar" | b"gz" | b"bz2" | b"xz" | b"zst" | b"cab"
            | b"iso" => FileKind::Archive,
            b"exe" | b"msi" | b"msix" | b"appx" | b"com" | b"scr" | b"dll" => {
                FileKind::Executable
            }
            b"lnk" | b"url" => FileKind::Shortcut,
            _ => FileKind::Generic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_compact() {
        // Si alguien añade un campo grande, este test avisa: el tamaño importa con 50.000 filas.
        assert!(std::mem::size_of::<Entry>() <= 48, "{}", std::mem::size_of::<Entry>());
    }

    #[test]
    fn kinds_from_extension() {
        assert_eq!(FileKind::from_name("foto.JPG"), FileKind::Image);
        assert_eq!(FileKind::from_name("main.rs"), FileKind::Code);
        assert_eq!(FileKind::from_name("sin_extension"), FileKind::Generic);
        assert_eq!(FileKind::from_name("raro."), FileKind::Generic);
        assert_eq!(FileKind::from_name("muy.largaextension"), FileKind::Generic);
    }

    #[test]
    fn folders_have_no_extension() {
        let e = Entry::new("carpeta.con.puntos", 0, 0, attr::DIRECTORY);
        assert_eq!(e.kind, FileKind::Folder);
        assert_eq!(e.extension(), None);
    }
}
