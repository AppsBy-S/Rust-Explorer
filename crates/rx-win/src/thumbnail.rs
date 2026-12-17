//! Miniaturas con la caché de miniaturas de Windows.
//!
//! `IShellItemImageFactory` es lo que usa el Explorador: devuelve la miniatura de
//! fotos, vídeos, PDF… usando los decodificadores instalados en el sistema y su
//! caché (`thumbcache_*.db`). Ventajas frente a decodificar nosotros las imágenes:
//! no añadimos un decodificador de cada formato, sirve también para vídeos y suele
//! ser instantáneo si el Explorador ya la generó alguna vez.
//!
//! Hay que llamarla desde un hilo con COM inicializado ([`crate::ComGuard`]).

use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
    GetObjectW, HGDIOBJ,
};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY};
use windows::core::HSTRING;

/// Imagen en memoria: RGBA con alfa premultiplicado, fila a fila de arriba abajo.
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Miniatura de `path` que quepa en `size`×`size` píxeles. `None` si el archivo no
/// tiene miniatura (entonces la app dibuja su propio icono).
pub fn thumbnail(path: &Path, size: u32) -> Option<Thumbnail> {
    // SAFETY: llamadas COM/GDI normales. El HBITMAP que devuelve GetImage es nuestro
    // y lo liberamos con DeleteObject; el DC temporal, con DeleteDC. Los búferes que
    // pasamos a GetObjectW / GetDIBits tienen el tamaño que esas funciones esperan.
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let side = size as i32;
        // THUMBNAILONLY: si no hay miniatura real, no queremos el icono genérico de Windows.
        let hbmp = factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?;

        let mut info = BITMAP::default();
        GetObjectW(HGDIOBJ(hbmp.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        let mut result = None;
        if w > 0 && h > 0 {
            // Pedimos 32 bits por píxel y altura negativa = filas de arriba abajo.
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = CreateCompatibleDC(None);
            let lines = GetDIBits(dc, hbmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
            let _ = DeleteDC(dc);
            if lines == h {
                result = Some(Thumbnail { width: w as u32, height: h as u32, rgba: bgra_to_rgba(px) });
            }
        }
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        result
    }
}

/// Windows da BGRA. Muchas miniaturas de fotos traen el alfa a 0 aunque sean
/// opacas (el formato antiguo de mapa de bits no usaba alfa): en ese caso lo
/// ponemos a 255, o se verían invisibles.
fn bgra_to_rgba(mut px: Vec<u8>) -> Vec<u8> {
    let all_transparent = px.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        if all_transparent {
            p[3] = 255;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_fix_only_when_fully_transparent() {
        assert_eq!(bgra_to_rgba(vec![1, 2, 3, 0, 4, 5, 6, 0]), vec![3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(bgra_to_rgba(vec![1, 2, 3, 0, 4, 5, 6, 9]), vec![3, 2, 1, 0, 6, 5, 4, 9]);
    }

    #[test]
    fn bmp_in_temp_folder_has_a_thumbnail() {
        // Un BMP de 32×32 rojo escrito a mano (cabecera de 54 bytes + píxeles BGR).
        let (w, h) = (32u32, 32u32);
        let row = (w * 3).div_ceil(4) * 4;
        let size = 54 + row * h;
        let mut b = Vec::new();
        b.extend_from_slice(b"BM");
        for v in [size, 0, 54, 40, w, h] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&[0u8; 24]);
        for _ in 0..h {
            for _ in 0..w {
                b.extend_from_slice(&[0, 0, 255]);
            }
            b.resize(b.len() + (row - w * 3) as usize, 0);
        }
        let dir = std::env::temp_dir().join(format!("rx-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rojo.bmp");
        std::fs::write(&file, &b).unwrap();

        let _com = crate::ComGuard::new();
        let t = thumbnail(&file, 64).expect("Windows debería dar miniatura de un BMP");
        assert!(t.width > 0 && t.height > 0);
        let mid = ((t.height / 2 * t.width + t.width / 2) * 4) as usize;
        assert!(t.rgba[mid] > 200 && t.rgba[mid + 2] < 50, "debería ser rojo: {:?}", &t.rgba[mid..mid + 4]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_file_has_no_thumbnail() {
        let _com = crate::ComGuard::new();
        assert!(thumbnail(Path::new("C:\\no-existe-rx\\nada.jpg"), 96).is_none());
    }
}
