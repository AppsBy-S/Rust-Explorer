//! Archivos comprimidos: RAR, ZIP, 7z, TAR, GZ, XZ, ISO, CAB…
//!
//! No llevamos ningún descompresor dentro. Usamos `tar.exe`, que viene con
//! Windows 10/11 (es *bsdtar* con *libarchive*) y sabe **leer** RAR y RAR5, ZIP,
//! 7z, TAR con gzip/bzip2/xz/zstd, ISO y CAB, y **crear** ZIP. Por qué así:
//!
//! - La librería oficial de RAR (`unrar`) tiene una licencia que no es libre.
//! - Cero kilobytes más en el ejecutable y cero código de descompresión que mantener.
//! - libarchive se niega por defecto a escribir fuera de la carpeta de destino
//!   (entradas con `..` o rutas absolutas), que es el ataque típico con archivos
//!   comprimidos maliciosos.
//!
//! Llamamos a `C:\Windows\System32\tar.exe` con su ruta completa: si hay otro
//! `tar` en el PATH (por ejemplo el GNU tar de Git), ese no lee RAR.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::ops::{NameStyle, unique_path};

/// Extensiones que se pueden abrir y extraer.
pub const EXTENSIONS: &[&str] = &[
    "rar", "zip", "7z", "tar", "gz", "tgz", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "tzst", "lz", "lzma", "cab", "iso",
    "cpio", "jar", "apk",
];

pub fn is_archive(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

/// Ruta de `tar.exe` de Windows.
pub fn tar_exe() -> PathBuf {
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    windir.join("System32").join("tar.exe")
}

/// Carpeta donde extraer `archive`: junto a él, con su nombre sin extensión
/// ("fotos.tar.gz" → "fotos"), y con " (2)" si ya existe. Nunca se mezcla con
/// una carpeta que ya estuviera ahí, así que extraer no sobrescribe nada.
pub fn extract_dest(archive: &Path) -> PathBuf {
    let dir = archive.parent().unwrap_or(Path::new("."));
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut stem = name.as_str();
    // Quita hasta dos extensiones conocidas (".tar.gz").
    for _ in 0..2 {
        if let Some((s, ext)) = stem.rsplit_once('.')
            && !s.is_empty()
            && (EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
        {
            stem = s;
        }
    }
    unique_path(dir, stem, NameStyle::Numbered)
}

/// Nombres de las entradas del archivo (para saber cuántas hay).
pub fn list(archive: &Path) -> std::io::Result<Vec<String>> {
    let out = command().arg("-t").arg("-f").arg(archive).output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(error_text(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// Extrae `archive` en `dest` (que se crea). `on_entry` recibe cada entrada a
/// medida que sale; `cancelled` se consulta cada 100 ms y detiene `tar`.
pub fn extract(
    archive: &Path,
    dest: &Path,
    cancelled: &dyn Fn() -> bool,
    on_entry: &mut dyn FnMut(&str),
) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    // -x extraer, -v nombrar cada entrada (por stderr: así contamos el progreso),
    // -f archivo, -C carpeta de destino.
    let mut cmd = command();
    cmd.arg("-x").arg("-v").arg("-f").arg(archive).arg("-C").arg(dest);
    run(cmd, cancelled, on_entry)
}

/// Comprime `names` (dentro de `dir`) en el ZIP `dest`. `-a` elige el formato por
/// la extensión del destino; `-C dir` hace que las rutas dentro del ZIP sean
/// relativas (sin "C:\Users\…").
pub fn create_zip(
    dir: &Path,
    names: &[String],
    dest: &Path,
    cancelled: &dyn Fn() -> bool,
    on_entry: &mut dyn FnMut(&str),
) -> std::io::Result<()> {
    let mut cmd = command();
    cmd.arg("-a").arg("-c").arg("-v").arg("-f").arg(dest).arg("-C").arg(dir).arg("--");
    cmd.args(names);
    let result = run(cmd, cancelled, on_entry);
    if result.is_err() {
        // Un ZIP a medias no sirve para nada: lo quitamos (lo acabamos de crear nosotros).
        let _ = std::fs::remove_file(dest);
    }
    result
}

fn command() -> Command {
    let mut cmd = Command::new(tar_exe());
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: sin esto, lanzar un programa de consola desde una app
        // de ventana hace aparecer una consola negra un instante.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null());
    cmd
}

/// Ejecuta `tar`, pasa cada línea "x nombre"/"a nombre" a `on_entry` y recoge las
/// líneas de error. Lee la salida en un hilo aparte para poder comprobar la
/// cancelación mientras `tar` trabaja.
fn run(mut cmd: Command, cancelled: &dyn Fn() -> bool, on_entry: &mut dyn FnMut(&str)) -> std::io::Result<()> {
    let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
    let stderr = child.stderr.take().expect("stderr con tubería");
    let (tx, rx) = crossbeam_channel::unbounded::<String>();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut errors = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => match line.split_once(' ') {
                Some(("x" | "a", name)) => on_entry(name),
                _ => errors.push(line),
            },
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelado"));
        }
    }
    let _ = reader.join();
    let status = child.wait()?;
    if status.success() { Ok(()) } else { Err(std::io::Error::other(error_text(errors.join("\n").as_bytes()))) }
}

/// Mensaje de error de `tar`, en una línea y sin el prefijo "tar: ".
fn error_text(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().map(|l| l.trim_start_matches("tar.exe: ").trim_start_matches("tar: ")).collect();
    let msg = lines.join(" · ");
    if msg.contains("passphrase") || msg.contains("encrypted") || msg.contains("Encryption") {
        "el archivo está protegido con contraseña (todavía no se admite)".into()
    } else if msg.is_empty() {
        "tar.exe no pudo leer el archivo".into()
    } else {
        msg
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn recognises_archives() {
        assert!(is_archive("x.RAR") && is_archive("a.tar.gz") && is_archive("b.7z"));
        assert!(!is_archive("rar") && !is_archive("notas.txt"));
    }

    #[test]
    fn dest_strips_extensions_and_never_collides() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(extract_dest(&dir.path().join("fotos.tar.gz")), dir.path().join("fotos"));
        std::fs::create_dir(dir.path().join("fotos")).unwrap();
        assert_eq!(extract_dest(&dir.path().join("fotos.zip")), dir.path().join("fotos (2)"));
    }

    #[test]
    fn zip_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), "hola").unwrap();
        std::fs::write(src.join("sub").join("ñandú.txt"), "pájaro").unwrap();

        let zip = dir.path().join("prueba.zip");
        let mut added = 0;
        create_zip(&src, &["a.txt".into(), "sub".into()], &zip, &|| false, &mut |_| added += 1).unwrap();
        assert!(added >= 2);
        assert!(list(&zip).unwrap().len() >= 2);

        let dest = extract_dest(&zip);
        let mut seen = 0;
        extract(&zip, &dest, &|| false, &mut |_| seen += 1).unwrap();
        assert!(seen >= 2);
        assert_eq!(std::fs::read_to_string(dest.join("a.txt")).unwrap(), "hola");
        assert_eq!(std::fs::read_to_string(dest.join("sub").join("ñandú.txt")).unwrap(), "pájaro");
    }

    /// CRC-32 (el de ZIP y RAR), bit a bit: lento pero suficiente para un test.
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// Construye a mano un RAR (formato 4, un archivo "almacenado" sin comprimir).
    /// No podemos crear RAR con herramientas libres, así que lo armamos byte a byte
    /// siguiendo la especificación: firma, cabecera de archivo, cabecera del
    /// fichero con sus datos y bloque final. Cada cabecera lleva los 16 bits bajos
    /// del CRC-32 de su contenido.
    fn tiny_rar(name: &str, data: &[u8]) -> Vec<u8> {
        let block = |body: Vec<u8>| -> Vec<u8> {
            let crc = (crc32(&body) & 0xFFFF) as u16;
            let mut v = crc.to_le_bytes().to_vec();
            v.extend(body);
            v
        };
        let mut out = b"Rar!\x1a\x07\x00".to_vec();
        // Cabecera de archivo: tipo 0x73, sin opciones, 13 bytes.
        out.extend(block(vec![0x73, 0, 0, 13, 0, 0, 0, 0, 0, 0, 0]));
        // Cabecera del fichero: tipo 0x74, con tamaño de datos (0x8000).
        let mut h = vec![0x74, 0x00, 0x80];
        h.extend(((32 + name.len()) as u16).to_le_bytes());
        h.extend((data.len() as u32).to_le_bytes()); // tamaño comprimido
        h.extend((data.len() as u32).to_le_bytes()); // tamaño real
        h.push(2); // creado en Windows
        h.extend(crc32(data).to_le_bytes());
        h.extend(0x5A21_0000u32.to_le_bytes()); // fecha DOS (2025-01-01)
        h.push(20); // versión 2.0 para extraer
        h.push(0x30); // método: almacenado
        h.extend((name.len() as u16).to_le_bytes());
        h.extend(0x20u32.to_le_bytes()); // atributo "archivo"
        h.extend(name.as_bytes());
        out.extend(block(h));
        out.extend(data);
        // Bloque final estándar.
        out.extend([0xC4, 0x3D, 0x7B, 0x00, 0x40, 0x07, 0x00]);
        out
    }

    #[test]
    fn reads_rar() {
        let dir = tempfile::tempdir().unwrap();
        let rar = dir.path().join("prueba.rar");
        std::fs::write(&rar, tiny_rar("hola.txt", b"contenido de prueba")).unwrap();
        assert_eq!(list(&rar).unwrap(), vec!["hola.txt".to_string()]);
        let dest = extract_dest(&rar);
        extract(&rar, &dest, &|| false, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("hola.txt")).unwrap(), "contenido de prueba");
    }

    #[test]
    fn broken_archive_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("roto.rar");
        std::fs::write(&bad, b"esto no es un rar").unwrap();
        assert!(extract(&bad, &dir.path().join("x"), &|| false, &mut |_| {}).is_err());
    }
}
