//! Portapapeles de archivos compatible con el Explorador de Windows.
//!
//! Windows pasa listas de archivos con el formato `CF_HDROP`: una estructura
//! `DROPFILES` seguida de las rutas en UTF-16, cada una terminada en un 0 y la
//! lista terminada en un 0 extra. Además, el formato registrado
//! "Preferred DropEffect" dice si el usuario hizo Copiar (1|4) o Cortar (2).
//!
//! Usando estos formatos, copiar en Rust Explorer y pegar en el Explorador (o al
//! revés) funciona igual que entre dos ventanas del Explorador.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, POINT};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::w;

const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
const DROPEFFECT_LINK: u32 = 4;

/// Cierra el portapapeles al salir del ámbito, pase lo que pase (RAII).
struct OpenGuard;
impl Drop for OpenGuard {
    fn drop(&mut self) {
        // SAFETY: solo se crea tras un OpenClipboard con éxito.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open(hwnd: Option<HWND>) -> Result<OpenGuard, String> {
    // Otro programa puede tener el portapapeles abierto un instante: reintentamos.
    for _ in 0..10 {
        // SAFETY: abrir el portapapeles no tiene requisitos especiales.
        if unsafe { OpenClipboard(hwnd) }.is_ok() {
            return Ok(OpenGuard);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Err("El portapapeles está ocupado por otro programa.".into())
}

/// Copia memoria a un bloque global nuevo (lo que pide SetClipboardData).
fn global_from_bytes(bytes: &[u8]) -> Result<HGLOBAL, String> {
    // SAFETY: reservamos exactamente `bytes.len()` bytes, los bloqueamos para
    // obtener un puntero, copiamos y desbloqueamos. Si SetClipboardData acepta el
    // bloque, pasa a ser del sistema y NO debemos liberarlo.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.message())?;
        let ptr = GlobalLock(h) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(h));
            return Err("GlobalLock falló".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}

fn set_data(format: u32, h: HGLOBAL) -> Result<(), String> {
    // SAFETY: `h` es un bloque global válido; si la llamada falla seguimos siendo
    // sus dueños y lo liberamos.
    unsafe {
        if let Err(e) = SetClipboardData(format, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(e.message());
        }
    }
    Ok(())
}

/// Pone archivos en el portapapeles. `cut = true` equivale a Cortar.
///
/// `hwnd` debe ser la ventana de la app: con una ventana nula, Windows deja el
/// portapapeles sin dueño y `SetClipboardData` falla.
pub fn set_files(hwnd: isize, paths: &[PathBuf], cut: bool) -> Result<(), String> {
    // 1. DROPFILES + rutas UTF-16 con doble terminador.
    let header = DROPFILES {
        pFiles: std::mem::size_of::<DROPFILES>() as u32,
        pt: POINT::default(),
        fNC: false.into(),
        fWide: true.into(),
    };
    let mut bytes = Vec::new();
    // SAFETY: DROPFILES es una estructura C sin punteros; leer sus bytes es seguro.
    bytes.extend_from_slice(unsafe {
        std::slice::from_raw_parts(&header as *const DROPFILES as *const u8, std::mem::size_of::<DROPFILES>())
    });
    for p in paths {
        for unit in p.as_os_str().encode_wide().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());

    // 2. El efecto preferido: mover (cortar) o copiar.
    let effect: u32 = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };

    let _guard = open(Some(HWND(hwnd as *mut _)))?;
    // SAFETY: el portapapeles está abierto por nosotros (guard).
    unsafe { EmptyClipboard() }.map_err(|e| e.message())?;
    set_data(CF_HDROP.0 as u32, global_from_bytes(&bytes)?)?;
    // SAFETY: registrar un formato con nombre es idempotente y no tiene requisitos.
    let fmt = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    set_data(fmt, global_from_bytes(&effect.to_le_bytes())?)?;
    Ok(())
}

/// Lee archivos del portapapeles. Devuelve las rutas y si eran un "Cortar".
pub fn get_files() -> Option<(Vec<PathBuf>, bool)> {
    // SAFETY: consulta sin efectos secundarios.
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.ok()?;
    let _guard = open(None).ok()?;
    // SAFETY: con el portapapeles abierto, el HANDLE devuelto es un HDROP válido
    // hasta que lo cerremos. DragQueryFileW con índice 0xFFFFFFFF devuelve el número
    // de archivos; con un índice y búfer vacío, la longitud de esa ruta.
    unsafe {
        let handle = GetClipboardData(CF_HDROP.0 as u32).ok()?;
        let hdrop = HDROP(handle.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            let written = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            paths.push(PathBuf::from(OsString::from_wide(&buf[..written])));
        }

        let fmt = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        let mut cut = false;
        if let Ok(h) = GetClipboardData(fmt) {
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u32;
            if !ptr.is_null() {
                let effect = ptr.read_unaligned();
                cut = effect & DROPEFFECT_MOVE != 0 && effect & DROPEFFECT_COPY == 0;
                let _ = GlobalUnlock(HGLOBAL(h.0));
            }
        }
        Some((paths, cut))
    }
}

/// Vacía el portapapeles (tras pegar algo que se había cortado, como hace Windows).
pub fn clear(hwnd: isize) {
    if let Ok(_guard) = open(Some(HWND(hwnd as *mut _))) {
        // SAFETY: portapapeles abierto por nosotros.
        let _ = unsafe { EmptyClipboard() };
    }
}

/// Texto del portapapeles (para pegar en la barra de direcciones o al renombrar).
pub fn get_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    // SAFETY: consulta sin efectos secundarios.
    unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.ok()?;
    let _guard = open(None).ok()?;
    // SAFETY: con el portapapeles abierto, el bloque es texto UTF-16 terminado en 0;
    // lo leemos hasta el 0 con el bloque bloqueado y lo desbloqueamos después.
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT).ok()?;
        let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(HGLOBAL(h.0));
        Some(text)
    }
}
