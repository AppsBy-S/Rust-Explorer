//! Panel de vista previa: qué mostrar del elemento con el foco.
//!
//! `load` se ejecuta en un hilo de fondo (lee del disco). Para imágenes, vídeos y
//! PDF no carga nada aquí: la vista pide una miniatura grande a `thumbs.rs`.

use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

use rx_core::FileKind;

/// Como mucho leemos 64 KB y mostramos 400 líneas: es una vista previa, no un editor.
const MAX_BYTES: usize = 64 * 1024;
const MAX_LINES: usize = 400;

#[derive(Debug, Clone, Default)]
pub struct PreviewData {
    pub text: Option<String>,
    /// El texto se ha cortado (el archivo es más largo).
    pub truncated: bool,
    pub created: Option<SystemTime>,
    /// Para carpetas: cuántos elementos contiene (hasta 10.000).
    pub children: Option<usize>,
    pub error: Option<String>,
}

/// ¿Mostramos este tipo como imagen (miniatura grande)?
pub fn is_visual(kind: FileKind) -> bool {
    matches!(kind, FileKind::Image | FileKind::Video | FileKind::Pdf)
}

pub fn load(path: &Path, kind: FileKind, is_dir: bool) -> PreviewData {
    let mut data = PreviewData::default();
    match std::fs::metadata(path) {
        Ok(m) => data.created = m.created().ok(),
        Err(e) => {
            data.error = Some(e.to_string());
            return data;
        }
    }
    if is_dir {
        data.children = std::fs::read_dir(path).ok().map(|r| r.take(10_000).count());
        return data;
    }
    if matches!(kind, FileKind::Text | FileKind::Code) || looks_textual(path) {
        read_text(path, &mut data);
    }
    data
}

/// Extensiones de texto que no clasificamos como código ni texto pero que se
/// leen bien (configuración, registros…).
fn looks_textual(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "log" | "ini" | "cfg" | "conf" | "csv" | "tsv" | "env" | "gitignore" | "editorconfig")
}

fn read_text(path: &Path, data: &mut PreviewData) {
    let mut buf = Vec::with_capacity(MAX_BYTES);
    let read = std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut buf));
    if let Err(e) = read {
        data.error = Some(e.to_string());
        return;
    }
    let mut truncated = buf.len() > MAX_BYTES;
    buf.truncate(MAX_BYTES);
    let Some(text) = decode(&buf) else { return }; // binario: sin vista de texto
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        if i == MAX_LINES {
            truncated = true;
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    data.text = Some(out);
    data.truncated = truncated;
}

/// UTF-8 (con o sin BOM) o UTF-16 con BOM (habitual en archivos de Windows).
/// Si parece binario (bytes nulos en UTF-8), devuelve `None`.
fn decode(buf: &[u8]) -> Option<String> {
    if let Some(rest) = buf.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    let buf = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(buf);
    if buf.contains(&0) {
        return None;
    }
    // Al cortar a 64 KB podemos partir un carácter: `from_utf8_lossy` lo sustituye.
    Some(String::from_utf8_lossy(buf).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_utf16_and_rejects_binary() {
        assert_eq!(decode("hola ñ".as_bytes()).as_deref(), Some("hola ñ"));
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a']).as_deref(), Some("a"));
        assert_eq!(decode(&[0xFF, 0xFE, b'h', 0, b'i', 0]).as_deref(), Some("hi"));
        assert_eq!(decode(&[1, 0, 2, 3]), None);
    }

    #[test]
    fn long_text_is_truncated_in_temp_folder() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("largo.txt");
        std::fs::write(&f, "línea\n".repeat(1000)).unwrap();
        let d = load(&f, FileKind::Text, false);
        assert!(d.truncated);
        assert_eq!(d.text.unwrap().lines().count(), MAX_LINES);
    }
}
