//! Ordenación de entradas como la del Explorador de Windows.
//!
//! Dos ideas importantes:
//!
//! 1. **Orden natural**: "archivo2" va antes que "archivo10", como hace Windows
//!    (`StrCmpLogicalW`). Una comparación de texto normal pondría "10" antes que "2".
//! 2. **Ordenamos índices, no entradas**: la lista guarda un `Vec<u32>` con el orden.
//!    Mover un `u32` es más barato que mover una `Entry`, y como las entradas nunca
//!    cambian de posición, la selección (que guarda índices de entrada) sigue siendo
//!    válida al reordenar.

use std::cmp::Ordering;

use crate::entry::Entry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortKey {
    Name,
    Modified,
    /// Por tipo. Aproximación: familia y después extensión. Windows ordena por el
    /// nombre de tipo traducido ("Documento de texto"), que solo conoce el shell;
    /// la diferencia es mínima y así el núcleo no depende de Windows.
    Type,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SortSpec {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self { key: SortKey::Name, descending: false }
    }
}

impl SortSpec {
    /// Compara dos entradas según esta especificación.
    ///
    /// Las carpetas siempre van primero, en cualquier dirección: es lo que más se
    /// usa en la práctica. Los empates se deshacen por nombre para que el orden
    /// sea estable y predecible.
    pub fn compare(&self, a: &Entry, b: &Entry) -> Ordering {
        // `true > false`, así que invertimos para que las carpetas (true) vayan antes.
        let folders_first = b.is_dir().cmp(&a.is_dir());
        if folders_first != Ordering::Equal {
            return folders_first;
        }
        let primary = match self.key {
            SortKey::Name => Ordering::Equal,
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Type => a.kind.cmp(&b.kind).then_with(|| {
                let ea = a.extension().unwrap_or("");
                let eb = b.extension().unwrap_or("");
                cmp_ignore_case(ea, eb)
            }),
        };
        let ord = primary.then_with(|| natural_cmp(&a.name, &b.name));
        if self.descending { ord.reverse() } else { ord }
    }
}

/// Ordena `order` (índices en `entries`) por completo. O(n log n).
pub fn sort_indices(entries: &[Entry], order: &mut [u32], spec: SortSpec) {
    // `sort_unstable_by` no reserva memoria extra y es más rápido que `sort_by`.
    // La estabilidad no importa porque `compare` nunca devuelve Equal para dos
    // nombres distintos, y en una carpeta los nombres son únicos.
    order.sort_unstable_by(|&i, &j| spec.compare(&entries[i as usize], &entries[j as usize]));
}

/// Inserta entradas nuevas (`new_from..entries.len()`) en un orden ya existente.
///
/// Mientras una carpeta grande llega en lotes, reordenar todo en cada lote costaría
/// O(n log n) cada vez. En su lugar ordenamos solo el lote nuevo y lo **fusionamos**
/// con el orden existente en O(n), como el último paso de un *merge sort*.
pub fn merge_new(entries: &[Entry], order: &mut Vec<u32>, new_from: usize, spec: SortSpec) {
    let mut batch: Vec<u32> = (new_from as u32..entries.len() as u32).collect();
    sort_indices(entries, &mut batch, spec);
    if order.is_empty() {
        *order = batch;
        return;
    }
    let old = std::mem::take(order);
    let mut merged = Vec::with_capacity(old.len() + batch.len());
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < batch.len() {
        let a = &entries[old[i] as usize];
        let b = &entries[batch[j] as usize];
        if spec.compare(a, b) != Ordering::Greater {
            merged.push(old[i]);
            i += 1;
        } else {
            merged.push(batch[j]);
            j += 1;
        }
    }
    merged.extend_from_slice(&old[i..]);
    merged.extend_from_slice(&batch[j..]);
    *order = merged;
}

/// Comparación sin distinguir mayúsculas, carácter a carácter.
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().map(fold);
    let mut ib = b.chars().map(fold);
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            _ => {}
        }
    }
}

/// Convierte un carácter en un "peso" de ordenación.
///
/// - Ignora mayúsculas: camino rápido para ASCII (la inmensa mayoría de nombres).
/// - Ignora acentos en las vocales y la ç: "Ábaco" se ordena junto a "abaco".
/// - La ñ va justo después de la n, como en español.
///
/// Multiplicamos por 2 para dejar hueco a la ñ (peso de la n + 1). No es una
/// colación completa por idioma (eso requeriría ICU o el shell de Windows), pero
/// cubre bien los nombres en español e inglés sin coste apreciable.
#[inline]
pub(crate) fn fold(c: char) -> u32 {
    if c.is_ascii() {
        return (c.to_ascii_lowercase() as u32) << 1;
    }
    let lower = c.to_lowercase().next().unwrap_or(c);
    let base = match lower {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'ç' => 'c',
        'ñ' => return (('n' as u32) << 1) | 1,
        other => other,
    };
    (base as u32) << 1
}

/// Orden natural sin distinguir mayúsculas: los tramos de dígitos se comparan como
/// números ("2" < "10"), el resto carácter a carácter.
///
/// No convertimos los números a `u64` porque un nombre puede tener 30 dígitos seguidos
/// y desbordaría. En su lugar: quitamos ceros a la izquierda y el número con más cifras
/// es el mayor; con las mismas cifras, basta comparar el texto.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    // Si todo es igual salvo los ceros a la izquierda ("a01" frente a "a1"),
    // usamos esto al final para que el orden sea total y determinista.
    let mut zeros_tiebreak = Ordering::Equal;

    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na = trim_zeros(&ab[si..i]);
            let nb = trim_zeros(&bb[sj..j]);
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if ord != Ordering::Equal {
                return ord;
            }
            if zeros_tiebreak == Ordering::Equal {
                // Más ceros a la izquierda va antes ("01" < "1"), como en Windows.
                zeros_tiebreak = (j - sj).cmp(&(i - si));
            }
            continue;
        }
        // Tramo de texto: avanzamos por caracteres UTF-8 completos, no por bytes.
        let ca = a[i..].chars().next().expect("índice en límite de carácter");
        let cb = b[j..].chars().next().expect("índice en límite de carácter");
        let (fa, fb) = (fold(ca), fold(cb));
        if fa != fb {
            return fa.cmp(&fb);
        }
        i += ca.len_utf8();
        j += cb.len_utf8();
    }
    // El más corto va primero; si son iguales sin distinguir mayúsculas, se
    // desempata por ceros y al final por el texto exacto.
    (ab.len() - i)
        .cmp(&(bb.len() - j))
        .then(zeros_tiebreak)
        .then_with(|| a.cmp(b))
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let first = digits.iter().position(|&d| d != b'0').unwrap_or(digits.len());
    &digits[first..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::attr;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<&str> = names.to_vec();
        v.sort_by(|a, b| natural_cmp(a, b));
        v.into_iter().map(String::from).collect()
    }

    #[test]
    fn numbers_are_compared_by_value() {
        assert_eq!(
            sorted(&["file10.txt", "file2.txt", "file1.txt"]),
            ["file1.txt", "file2.txt", "file10.txt"]
        );
    }

    #[test]
    fn case_is_ignored() {
        assert_eq!(sorted(&["b", "A", "a", "B"]), ["A", "a", "B", "b"]);
    }

    #[test]
    fn huge_numbers_do_not_overflow() {
        let big = "x123456789012345678901234567890";
        let small = "x99";
        assert_eq!(natural_cmp(small, big), Ordering::Less);
    }

    #[test]
    fn leading_zeros_are_deterministic() {
        assert_eq!(natural_cmp("a01", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("a1", "a01"), Ordering::Greater);
    }

    #[test]
    fn unicode_names() {
        assert_eq!(natural_cmp("Ábaco", "ábaco2"), Ordering::Less);
        // La ñ va entre la n y la o; los acentos no separan palabras.
        assert_eq!(sorted(&["oso", "ñu", "nube", "árbol", "zeta"]), ["árbol", "nube", "ñu", "oso", "zeta"]);
    }

    fn file(name: &str, size: u64) -> Entry {
        Entry::new(name, size, 0, 0)
    }

    #[test]
    fn folders_first_in_both_directions() {
        let entries = vec![file("a.txt", 5), Entry::new("zz", 0, 0, attr::DIRECTORY)];
        for descending in [false, true] {
            let mut order = vec![0, 1];
            sort_indices(&entries, &mut order, SortSpec { key: SortKey::Name, descending });
            assert_eq!(order[0], 1, "la carpeta debe ir primero (descending={descending})");
        }
    }

    #[test]
    fn sort_by_size_desc() {
        let entries = vec![file("a", 10), file("b", 30), file("c", 20)];
        let mut order = vec![0, 1, 2];
        sort_indices(&entries, &mut order, SortSpec { key: SortKey::Size, descending: true });
        assert_eq!(order, [1, 2, 0]);
    }

    #[test]
    fn merge_matches_full_sort() {
        let names: Vec<String> = (0..500).map(|i| format!("f{}", (i * 7919) % 1000)).collect();
        let entries: Vec<Entry> = names.iter().map(|n| file(n, 0)).collect();
        let spec = SortSpec::default();

        let mut merged = Vec::new();
        for start in (0..entries.len()).step_by(64) {
            let end = (start + 64).min(entries.len());
            merge_new(&entries[..end], &mut merged, start, spec);
        }
        let mut full: Vec<u32> = (0..entries.len() as u32).collect();
        sort_indices(&entries, &mut full, spec);
        assert_eq!(merged, full);
    }
}
