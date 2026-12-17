//! Integración **opcional y reversible** con Windows (Fase 5). Todo vive en
//! `HKEY_CURRENT_USER\Software\Classes`: afecta solo a tu usuario, no necesita
//! permisos de administrador y no toca nada del sistema.
//!
//! Tres interruptores, cada uno se puede poner y quitar sin dejar rastro:
//!
//! 1. **Menú de carpetas**: añade «Abrir con Rust Explorer» al clic derecho de
//!    carpetas, unidades y el fondo de una carpeta en el Explorador.
//! 2. **Abrir carpetas con Rust Explorer**: hace que esa sea la acción por
//!    defecto al abrir una carpeta desde fuera (escritorio, otros programas). Se
//!    guarda el valor anterior para restaurarlo tal cual.
//! 3. **Win+E**: el atajo abre Rust Explorer en vez del Explorador. Es la misma
//!    clave que usan otros exploradores (como Files): la de la carpeta «Inicio»
//!    del Explorador, `{52205fd8-…}`. No se toca si ya la usa otro programa.
//!
//! Lo que crea esta app lleva la marca `RustExplorer` para reconocerlo al quitarlo.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR};

/// Clave de la carpeta «Inicio» del Explorador: Win+E ejecuta su orden
/// `opennewwindow`. Si existe en HKCU con una orden, Windows usa esa.
const WIN_E_CLSID: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
const VERB: &str = "RustExplorer";
/// Donde guardamos el verbo por defecto que había antes (para restaurarlo).
const BACKUP: &str = "Software\\Rust Explorer\\Integracion";

/// Estado actual de los tres interruptores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    pub folder_menu: bool,
    pub default_folders: bool,
    pub win_e: bool,
}

/// Raíz de las claves. En la app es `Software\Classes`; los tests usan otra
/// para no tocar la configuración real.
#[derive(Debug, Clone)]
pub struct Registry {
    classes: String,
    backup: String,
}

impl Default for Registry {
    fn default() -> Self {
        Self { classes: "Software\\Classes".into(), backup: BACKUP.into() }
    }
}

fn check(e: WIN32_ERROR) -> Result<(), String> {
    if e.is_ok() { Ok(()) } else { Err(windows::core::Error::from(e.to_hresult()).message()) }
}

fn write(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let mut key = HKEY::default();
    // SAFETY: crea o abre la clave en HKCU; `key` es un puntero de salida válido y
    // la cerramos con RegCloseKey abajo.
    check(unsafe {
        RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(subkey), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut key, None)
    })?;
    // Texto UTF-16 terminado en cero, como bytes (lo que pide REG_SZ).
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: reinterpretar un &[u16] como &[u8] del doble de largo es válido
    // (u8 no tiene requisitos de alineación).
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    let name_h = name.map(HSTRING::from);
    let name_p = name_h.as_ref().map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr()));
    // SAFETY: clave abierta arriba; nombre y datos válidos durante la llamada.
    let r = check(unsafe { RegSetValueExW(key, name_p, None, REG_SZ, Some(bytes)) });
    // SAFETY: cerramos la clave abierta arriba.
    let _ = unsafe { RegCloseKey(key) };
    r
}

/// Valor de texto (o `None` si no existe).
fn read(subkey: &str, name: Option<&str>) -> Option<String> {
    let name_h = name.map(HSTRING::from);
    let name_p = name_h.as_ref().map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr()));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: `buf` tiene `size` bytes; Windows escribe como mucho eso.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(subkey), name_p, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    if r.is_err() {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn delete_tree(subkey: &str) -> Result<(), String> {
    // SAFETY: borra una clave (y lo que tiene debajo) de HKCU; cadena válida.
    let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) };
    if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(r) }
}

fn delete_value(subkey: &str, name: Option<&str>) -> Result<(), String> {
    let name_h = name.map(HSTRING::from);
    let name_p = name_h.as_ref().map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr()));
    // SAFETY: borra un valor de HKCU; cadenas válidas.
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(subkey), name_p) };
    if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(r) }
}

/// Avisa al Explorador de que cambiaron las asociaciones (para que lo note ya).
fn notify_shell() {
    // SAFETY: llamada sin punteros (los dos elementos son nulos).
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Lugares donde va el verbo «Abrir con Rust Explorer».
const MENU_PLACES: &[&str] = &["Directory\\shell", "Directory\\Background\\shell", "Drive\\shell"];
/// Lugares donde el verbo pasa a ser el de por defecto.
const DEFAULT_PLACES: &[&str] = &["Directory\\shell", "Drive\\shell"];

impl Registry {
    #[cfg(test)]
    fn scratch(name: &str) -> Self {
        Self { classes: format!("Software\\Rust Explorer Test\\{name}\\Classes"), backup: format!("Software\\Rust Explorer Test\\{name}\\Backup") }
    }

    fn key(&self, rel: &str) -> String {
        format!("{}\\{rel}", self.classes)
    }

    fn command(exe: &std::path::Path) -> String {
        // %V: la carpeta sobre la que se pulsó (también con el fondo de una carpeta).
        format!("\"{}\" \"%V\"", exe.display())
    }

    pub fn status(&self) -> Status {
        let ours = |cmd: Option<String>| cmd.is_some_and(|c| c.contains("rust-explorer"));
        Status {
            folder_menu: ours(read(&self.key(&format!("Directory\\shell\\{VERB}\\command")), None)),
            default_folders: read(&self.key("Directory\\shell"), None).as_deref() == Some(VERB),
            win_e: ours(read(&self.key(&format!("{WIN_E_CLSID}\\shell\\opennewwindow\\command")), None)),
        }
    }

    pub fn set_folder_menu(&self, exe: &std::path::Path, on: bool) -> Result<(), String> {
        if !on && self.status().default_folders {
            // Sin el verbo, "por defecto" apuntaría a nada: se quita también.
            self.set_default_folders(exe, false)?;
        }
        for place in MENU_PLACES {
            let verb = self.key(&format!("{place}\\{VERB}"));
            if on {
                write(&verb, None, "Abrir con Rust Explorer")?;
                write(&verb, Some("Icon"), &format!("\"{}\",0", exe.display()))?;
                write(&format!("{verb}\\command"), None, &Self::command(exe))?;
            } else {
                delete_tree(&verb)?;
            }
        }
        notify_shell();
        Ok(())
    }

    pub fn set_default_folders(&self, exe: &std::path::Path, on: bool) -> Result<(), String> {
        if on {
            if !self.status().folder_menu {
                self.set_folder_menu(exe, true)?;
            }
            for place in DEFAULT_PLACES {
                let shell = self.key(place);
                let current = read(&shell, None);
                if current.as_deref() != Some(VERB) {
                    // Guardamos lo que había ("" = no había nada) para restaurarlo.
                    write(&self.backup, Some(place), current.as_deref().unwrap_or(""))?;
                    write(&shell, None, VERB)?;
                }
            }
        } else {
            for place in DEFAULT_PLACES {
                let shell = self.key(place);
                if read(&shell, None).as_deref() == Some(VERB) {
                    match read(&self.backup, Some(place)).filter(|v| !v.is_empty()) {
                        Some(prev) => write(&shell, None, &prev)?,
                        None => delete_value(&shell, None)?,
                    }
                }
                delete_value(&self.backup, Some(place))?;
            }
        }
        notify_shell();
        Ok(())
    }

    pub fn set_win_e(&self, exe: &std::path::Path, on: bool) -> Result<(), String> {
        let clsid = self.key(WIN_E_CLSID);
        let command_key = format!("{clsid}\\shell\\opennewwindow\\command");
        let existing = read(&command_key, None);
        if on {
            if let Some(cmd) = &existing
                && !cmd.contains("rust-explorer")
            {
                return Err(format!("Win+E ya lo usa otro programa ({cmd}). Quítalo de ese programa primero."));
            }
            write(&command_key, None, &format!("\"{}\"", exe.display()))?;
            // Un "DelegateExecute" vacío hace que Windows use nuestra orden en vez de la suya.
            write(&command_key, Some("DelegateExecute"), "")?;
            write(&clsid, Some(VERB), "1")?;
        } else if existing.is_some_and(|c| c.contains("rust-explorer")) || read(&clsid, Some(VERB)).is_some() {
            // Solo borramos la clave si es nuestra.
            delete_tree(&clsid)?;
        }
        notify_shell();
        Ok(())
    }

    /// Quita todo (lo usa el desinstalador con `rust-explorer.exe --unregister`).
    pub fn remove_all(&self, exe: &std::path::Path) -> Result<(), String> {
        self.set_win_e(exe, false)?;
        self.set_default_folders(exe, false)?;
        self.set_folder_menu(exe, false)?;
        // Si la clave de copia de seguridad quedó vacía, fuera.
        let _ = delete_tree(&self.backup);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Las pruebas escriben en una clave propia de prueba
    /// (`HKCU\Software\Rust Explorer Test`), nunca en `Software\Classes`, y la borran al final.
    struct Cleanup(&'static str);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = delete_tree(&format!("Software\\Rust Explorer Test\\{}", self.0));
            // La clave común solo se borra si ya está vacía (los tests corren en paralelo).
            // SAFETY: RegDeleteKeyW no borra claves con subclaves; cadena válida.
            let _ = unsafe {
                windows::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from("Software\\Rust Explorer Test"))
            };
        }
    }

    #[test]
    fn switches_on_and_off_without_leftovers() {
        let _c = Cleanup("a");
        let reg = Registry::scratch("a");
        let exe = std::path::Path::new("C:\\Programas\\Rust Explorer\\rust-explorer.exe");
        // Simulamos que había un verbo por defecto previo en Directory\shell.
        write(&reg.key("Directory\\shell"), None, "none").unwrap();

        assert_eq!(reg.status(), Status::default());
        reg.set_default_folders(exe, true).unwrap();
        reg.set_win_e(exe, true).unwrap();
        assert_eq!(reg.status(), Status { folder_menu: true, default_folders: true, win_e: true });
        assert!(read(&reg.key("Directory\\shell\\RustExplorer\\command"), None).unwrap().contains("%V"));

        reg.remove_all(exe).unwrap();
        assert_eq!(reg.status(), Status::default());
        // Se restauró el valor anterior exacto.
        assert_eq!(read(&reg.key("Directory\\shell"), None).as_deref(), Some("none"));
        assert!(read(&reg.key(&format!("{WIN_E_CLSID}\\shell\\opennewwindow\\command")), None).is_none());
    }

    #[test]
    fn does_not_steal_win_e_from_another_app() {
        let _c = Cleanup("b");
        let reg = Registry::scratch("b");
        let other = reg.key(&format!("{WIN_E_CLSID}\\shell\\opennewwindow\\command"));
        write(&other, None, "\"C:\\Otro\\files.exe\"").unwrap();
        let exe = std::path::Path::new("C:\\x\\rust-explorer.exe");
        assert!(reg.set_win_e(exe, true).is_err());
        // Y al quitar lo nuestro, lo del otro programa sigue ahí.
        reg.set_win_e(exe, false).unwrap();
        assert_eq!(read(&other, None).as_deref(), Some("\"C:\\Otro\\files.exe\""));
    }
}
