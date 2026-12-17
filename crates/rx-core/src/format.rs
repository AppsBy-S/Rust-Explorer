//! Formato de tamaños para mostrar. Puro y sin dependencias, así que se prueba fácil.

/// Tamaño como lo muestra el Explorador en la columna "Tamaño": siempre en KB,
/// redondeando hacia arriba ("1 byte" → "1 KB") y con separador de miles.
pub fn size_column(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024);
    format!("{} KB", thousands(kb))
}

/// Tamaño legible para la barra de estado: "512 bytes", "1,5 MB", "2,04 GB".
pub fn size_human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // Tres cifras significativas, como Windows: 1,50 → "1,5"; 123,4 → "123".
    let text = if value >= 100.0 {
        format!("{value:.0}")
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    format!("{} {}", text.replace('.', ","), UNITS[unit])
}

/// 1234567 → "1.234.567" (separador de miles en español).
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_rounds_up_to_kb() {
        assert_eq!(size_column(0), "0 KB");
        assert_eq!(size_column(1), "1 KB");
        assert_eq!(size_column(1024), "1 KB");
        assert_eq!(size_column(1025), "2 KB");
        assert_eq!(size_column(5 * 1024 * 1024), "5.120 KB");
    }

    #[test]
    fn human_sizes() {
        assert_eq!(size_human(512), "512 bytes");
        assert_eq!(size_human(1536), "1,5 KB");
        assert_eq!(size_human(10 * 1024 * 1024), "10 MB");
        assert_eq!(size_human(150 * 1024 * 1024), "150 MB");
    }

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1.000");
        assert_eq!(thousands(50000), "50.000");
        assert_eq!(thousands(1234567), "1.234.567");
    }
}
