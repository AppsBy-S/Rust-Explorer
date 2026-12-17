//! Shell de Windows: carpetas conocidas, abrir con la app predeterminada y nombres de tipo.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEINFOW, SHGFI_TYPENAME,
    SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetKnownFolderPath, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, w};

/// Inicializa COM en el hilo actual y lo cierra al salir del ámbito (patrón RAII).
///
/// Muchas APIs del shell usan COM por debajo y exigen que el hilo lo haya
/// inicializado. Usamos un "apartamento de un solo hilo" (STA) porque es lo que
/// piden las extensiones del shell. Cada hilo de fondo que use el shell crea uno.
pub struct ComGuard {
    initialized: bool,
    /// Un puntero crudo no es `Send`: así el compilador impide mover el guard a otro hilo.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl ComGuard {
    pub fn new() -> Self {
        let flags = COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0);
        // SAFETY: el puntero reservado debe ser nulo (None). La llamada solo afecta
        // a este hilo. Si COM ya estaba iniciado devuelve S_FALSE, que también es
        // éxito y también hay que equilibrar con CoUninitialize.
        let hr = unsafe { CoInitializeEx(None, flags) };
        Self { initialized: hr.is_ok(), _not_send: std::marker::PhantomData }
    }
}

impl Default for ComGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: equilibra el CoInitializeEx con éxito de este mismo hilo
            // (ComGuard no es Send, así que no puede cambiar de hilo).
            unsafe { CoUninitialize() };
        }
    }
}

/// Carpetas especiales del usuario que aparecen en el panel lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnownFolder {
    Profile,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
}

impl KnownFolder {
    pub const QUICK_ACCESS: [KnownFolder; 6] = [
        KnownFolder::Desktop,
        KnownFolder::Downloads,
        KnownFolder::Documents,
        KnownFolder::Pictures,
        KnownFolder::Music,
        KnownFolder::Videos,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KnownFolder::Profile => "Carpeta personal",
            KnownFolder::Desktop => "Escritorio",
            KnownFolder::Downloads => "Descargas",
            KnownFolder::Documents => "Documentos",
            KnownFolder::Pictures => "Imágenes",
            KnownFolder::Music => "Música",
            KnownFolder::Videos => "Vídeos",
        }
    }

    fn guid(self) -> &'static GUID {
        match self {
            KnownFolder::Profile => &FOLDERID_Profile,
            KnownFolder::Desktop => &FOLDERID_Desktop,
            KnownFolder::Downloads => &FOLDERID_Downloads,
            KnownFolder::Documents => &FOLDERID_Documents,
            KnownFolder::Pictures => &FOLDERID_Pictures,
            KnownFolder::Music => &FOLDERID_Music,
            KnownFolder::Videos => &FOLDERID_Videos,
        }
    }
}

/// Ruta real de una carpeta conocida. Usar la API (y no `%USERPROFILE%\Documents`)
/// importa: si el usuario movió "Documentos" a otro disco o a OneDrive, esto lo sabe.
///
/// Solo lee el registro: es rápida y se puede llamar al arrancar.
pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    // SAFETY: pasamos un GUID válido y estático. Si tiene éxito, Windows reserva la
    // cadena con CoTaskMemAlloc y nos cede su propiedad: la copiamos y la liberamos
    // con CoTaskMemFree justo después, también si está vacía.
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder.guid(), KF_FLAG_DEFAULT, None).ok()?;
        let path = PathBuf::from(OsString::from_wide(pwstr.as_wide()));
        CoTaskMemFree(Some(pwstr.as_ptr() as *const _));
        Some(path)
    }
}

/// Abre un archivo con su aplicación predeterminada (como hacer doble clic).
///
/// **Puede bloquear**: algunos programas tardan en responder al shell. Llamar
/// siempre desde un hilo de fondo con un [`ComGuard`] activo.
pub fn open_default(path: &Path) -> Result<(), String> {
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: todas las cadenas son HSTRING válidas que viven hasta el final de la
    // llamada; el resto de parámetros son opcionales y van vacíos.
    let result = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    // ShellExecute devuelve un "HINSTANCE" que en realidad es un código: > 32 = éxito.
    let code = result.0 as isize;
    if code > 32 { Ok(()) } else { Err(format!("No se pudo abrir (código {code})")) }
}

/// Nombre del tipo de archivo tal como lo muestra Windows ("Documento de texto").
///
/// `ext` sin el punto. `None` = carpeta. Con `SHGFI_USEFILEATTRIBUTES` Windows
/// **no** toca el disco: solo consulta el registro por la extensión. Aun así lo
/// llamamos desde hilos de fondo y guardamos el resultado en caché por extensión.
/// Requiere un [`ComGuard`] en el hilo.
pub fn type_name(ext: Option<&str>) -> Option<String> {
    let (name, attrs) = match ext {
        Some(ext) => (HSTRING::from(format!("archivo.{ext}")), FILE_ATTRIBUTE_NORMAL),
        None => (HSTRING::from("carpeta"), FILE_ATTRIBUTE_DIRECTORY),
    };
    let mut info = SHFILEINFOW::default();
    // SAFETY: `info` es una estructura válida en la pila y pasamos su tamaño exacto.
    // Windows escribe en ella un texto terminado en cero dentro de su array fijo.
    let ok = unsafe {
        SHGetFileInfoW(
            &name,
            attrs,
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = info.szTypeName.iter().position(|&c| c == 0).unwrap_or(info.szTypeName.len());
    let text = String::from_utf16_lossy(&info.szTypeName[..len]);
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Solo lecturas del registro: no tocan carpetas del usuario.
    #[test]
    fn type_names_resolve() {
        let _com = ComGuard::new();
        assert!(type_name(Some("txt")).is_some());
        assert!(type_name(None).is_some());
    }

    #[test]
    fn profile_folder_exists() {
        assert!(known_folder(KnownFolder::Profile).is_some_and(|p| p.is_dir()));
    }
}