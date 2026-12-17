//! Integración con el Shell de Windows a demanda del usuario:
//!
//! - `context_menu`: el menú clásico del clic derecho («Más opciones»), con lo
//!   que añaden otros programas (7-Zip, antivirus, «Enviar a»…).
//! - `open_with`: el diálogo «Abrir con» de Windows.
//! - `properties`: la ventana de Propiedades de Windows.
//!
//! Todas se llaman **desde el hilo de la interfaz**: los menús y diálogos de
//! Windows necesitan la ventana y su bucle de mensajes, y ese hilo ya tiene COM
//! inicializado como STA (winit llama a `OleInitialize` para arrastrar y soltar).
//! El menú es modal: mientras está abierto, la ventana no se redibuja (igual que
//! en el Explorador).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, CMF_CANRENAME, CMF_EXPLORE, CMIC_MASK_PTINVOKE, CMINVOKECOMMANDINFO,
    CMINVOKECOMMANDINFOEX, DefSubclassProc, GCS_VERBW, IContextMenu, IContextMenu3, ILFindLastID, ILFree,
    IShellFolder, IShellItemArray, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_REGISTER_EXT, OPENASINFO,
    RemoveWindowSubclass, SHBindToObject, SHBindToParent, SHCreateShellItemArrayFromIDLists, SHMultiFileProperties,
    SHOP_FILEPATH, SHObjectProperties, SHOpenWithDialog, SHParseDisplayName, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetCursorPos, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR, PSTR};

/// Lo que eligió el usuario en el menú, cuando la app debe hacerlo ella misma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutcome {
    /// Cerró el menú o Windows ya hizo lo elegido.
    Done,
    /// Eligió «Cambiar nombre»: el menú de Windows no sabe renombrar dentro de
    /// nuestra lista, así que lo hace la app.
    Rename,
}

/// PIDLs (identificadores del Shell) que se liberan solos al salir.
struct Pidls(Vec<*mut ITEMIDLIST>);

impl Pidls {
    fn parse(paths: &[PathBuf]) -> Result<Self, String> {
        let mut out = Pidls(Vec::with_capacity(paths.len()));
        for p in paths {
            let mut pidl = std::ptr::null_mut();
            // SAFETY: `pidl` es un puntero de salida válido; si va bien, Windows
            // nos da un PIDL que liberamos con ILFree en `Drop`.
            unsafe { SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut pidl, 0, None) }
                .map_err(|e| format!("{}: {}", p.display(), e.message()))?;
            out.0.push(pidl);
        }
        Ok(out)
    }

    fn as_const(&self) -> Vec<*const ITEMIDLIST> {
        self.0.iter().map(|&p| p as *const _).collect()
    }
}

impl Drop for Pidls {
    fn drop(&mut self) {
        for &p in &self.0 {
            // SAFETY: cada PIDL vino de SHParseDisplayName y se libera una vez.
            unsafe { ILFree(Some(p)) };
        }
    }
}

/// "Los campos *W son válidos" (SEE_MASK_UNICODE en shellapi.h; windows-rs no lo exporta
/// con el nombre de CMINVOKECOMMANDINFOEX).
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;

thread_local! {
    /// El menú abierto, para reenviarle los mensajes de sus submenús (ver `subclass_proc`).
    static ACTIVE: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) };
}

/// Recibe los mensajes de la ventana mientras el menú está abierto. Los submenús
/// que rellenan otros programas («Enviar a», «Abrir con») se dibujan y se llenan
/// al vuelo con estos mensajes: sin reenviarlos, aparecerían vacíos.
unsafe extern "system" fn subclass_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        let handled = ACTIVE.with(|a| {
            let a = a.borrow();
            let cm = a.as_ref()?;
            let mut result = LRESULT(0);
            // SAFETY: reenviamos el mensaje tal cual nos llega; `result` es un
            // puntero de salida válido durante la llamada.
            unsafe { cm.HandleMenuMsg2(msg, wp, lp, Some(&mut result)) }.ok().map(|()| result)
        });
        if let Some(r) = handled {
            return r;
        }
    }
    // SAFETY: lo demás sigue su camino normal hacia winit.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Muestra el menú clásico de Windows en la posición del ratón, sobre `paths`
/// (todos de la carpeta `dir`) o, si `paths` está vacío, sobre la propia carpeta.
pub fn context_menu(hwnd: isize, dir: &Path, paths: &[PathBuf]) -> Result<MenuOutcome, String> {
    let hwnd = HWND(hwnd as *mut _);
    let cm: IContextMenu = if paths.is_empty() {
        let pidl = Pidls::parse(&[dir.to_path_buf()])?;
        // SAFETY: el PIDL es válido mientras viva `pidl`.
        let folder: IShellFolder = unsafe { SHBindToObject(None, pidl.0[0], None) }.map_err(|e| e.message())?;
        // SAFETY: llamada COM normal sobre una interfaz válida.
        unsafe { folder.CreateViewObject(hwnd) }.map_err(|e| e.message())?
    } else {
        let pidls = Pidls::parse(paths)?;
        let mut last = std::ptr::null_mut();
        // SAFETY: PIDL válido; `last` apunta dentro de ese mismo PIDL (no se libera aparte).
        let parent: IShellFolder = unsafe { SHBindToParent(pidls.0[0], Some(&mut last)) }.map_err(|e| e.message())?;
        // El "último trozo" de cada PIDL es el elemento relativo a su carpeta.
        // SAFETY: ILFindLastID devuelve un puntero dentro del PIDL, válido mientras viva `pidls`.
        let children: Vec<*const ITEMIDLIST> = pidls.as_const().iter().map(|&p| unsafe { ILFindLastID(p) } as *const _).collect();
        // SAFETY: carpeta e hijos válidos; pedimos IContextMenu.
        unsafe { parent.GetUIObjectOf(hwnd, &children, None) }.map_err(|e| e.message())?
    };

    // SAFETY: crear un menú vacío no tiene requisitos; se destruye al final.
    let menu = unsafe { CreatePopupMenu() }.map_err(|e| e.message())?;
    const FIRST: u32 = 1;
    // SAFETY: menú válido; los números de orden van de FIRST a 0x7FFF.
    let hr = unsafe { cm.QueryContextMenu(menu, 0, FIRST, 0x7FFF, CMF_EXPLORE | CMF_CANRENAME) };
    if hr.is_err() {
        // SAFETY: menú creado arriba.
        let _ = unsafe { DestroyMenu(menu) };
        return Err(hr.message());
    }

    let mut pt = POINT::default();
    // SAFETY: puntero de salida válido.
    let _ = unsafe { GetCursorPos(&mut pt) };
    ACTIVE.with(|a| *a.borrow_mut() = cm.cast::<IContextMenu3>().ok());
    // SAFETY: subclase temporal de nuestra propia ventana, quitada justo después.
    let _ = unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), 0x5258, 0) };
    // SAFETY: menú y ventana válidos. Con TPM_RETURNCMD devuelve el número elegido (0 = nada).
    let chosen = unsafe { TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None) }.0 as u32;
    // SAFETY: deshace la subclase puesta arriba.
    let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass_proc), 0x5258) };
    ACTIVE.with(|a| *a.borrow_mut() = None);

    let mut outcome = Ok(MenuOutcome::Done);
    if chosen >= FIRST {
        let id = (chosen - FIRST) as usize;
        if verb(&cm, id).as_deref() == Some("rename") {
            outcome = Ok(MenuOutcome::Rename);
        } else {
            let dir_w = HSTRING::from(dir.as_os_str());
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                hwnd,
                // "MAKEINTRESOURCE": el número de orden se pasa disfrazado de puntero.
                lpVerb: PCSTR(id as *const u8),
                lpVerbW: PCWSTR(id as *const u16),
                lpDirectoryW: PCWSTR(dir_w.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: pt,
                ..Default::default()
            };
            // SAFETY: `info` es una CMINVOKECOMMANDINFOEX completa (cbSize lo dice)
            // y vive durante la llamada, igual que `dir_w`.
            outcome = unsafe { cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO) }
                .map(|()| MenuOutcome::Done)
                .map_err(|e| e.message());
        }
    }
    // SAFETY: menú creado arriba.
    let _ = unsafe { DestroyMenu(menu) };
    outcome
}

/// Nombre interno ("verbo") de una orden del menú, como "rename" o "delete".
fn verb(cm: &IContextMenu, id: usize) -> Option<String> {
    let mut buf = [0u16; 64];
    // SAFETY: con GCS_VERBW Windows escribe texto UTF-16 en `buf`, como mucho 64 caracteres.
    unsafe { cm.GetCommandString(id, GCS_VERBW, None, PSTR(buf.as_mut_ptr() as *mut u8), buf.len() as u32) }.ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Diálogo «Abrir con» de Windows. Si el usuario elige un programa, Windows abre
/// el archivo con él (y puede recordarlo para ese tipo).
pub fn open_with(hwnd: isize, path: &Path) -> Result<(), String> {
    let file = HSTRING::from(path.as_os_str());
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC,
    };
    // SAFETY: `info` y `file` viven durante la llamada (el diálogo es modal).
    match unsafe { SHOpenWithDialog(Some(HWND(hwnd as *mut _)), &info) } {
        Ok(()) => Ok(()),
        // Cerrar el diálogo sin elegir devuelve "cancelado": no es un error.
        Err(e) if e.code().0 as u32 == 0x8007_04C7 => Ok(()),
        Err(e) => Err(e.message()),
    }
}

/// Ventana de Propiedades de Windows para uno o varios elementos.
pub fn properties(hwnd: isize, paths: &[PathBuf]) -> Result<(), String> {
    match paths {
        [] => Ok(()),
        [one] => {
            let name = HSTRING::from(one.as_os_str());
            // SAFETY: cadena válida durante la llamada; la ventana se abre aparte.
            let ok = unsafe { SHObjectProperties(Some(HWND(hwnd as *mut _)), SHOP_FILEPATH, &name, PCWSTR::null()) };
            if ok.as_bool() { Ok(()) } else { Err("Windows no pudo abrir las propiedades".into()) }
        }
        many => {
            let pidls = Pidls::parse(many)?;
            // SAFETY: PIDLs válidos mientras viva `pidls`; el objeto de datos se
            // obtiene igual que al arrastrar hacia fuera (ver dragdrop.rs).
            unsafe {
                let arr: IShellItemArray = SHCreateShellItemArrayFromIDLists(&pidls.as_const()).map_err(|e| e.message())?;
                let data: IDataObject = arr.BindToHandler(None, &BHID_DataObject).map_err(|e| e.message())?;
                SHMultiFileProperties(&data, 0).map_err(|e| e.message())
            }
        }
    }
}
