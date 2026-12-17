//! Colores en el TOML: `"#RRGGBB"` o `"#RRGGBBAA"` (la última pareja es la opacidad).

use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

/// Color sRGB con transparencia **no premultiplicada** (como se escribe en CSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const fn hex(hex: u32) -> Self {
        Self([(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255])
    }

    pub const fn hex_alpha(hex: u32) -> Self {
        Self([(hex >> 24) as u8, (hex >> 16) as u8, (hex >> 8) as u8, hex as u8])
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let hex = s.strip_prefix('#').ok_or_else(|| format!("el color «{s}» debe empezar por #"))?;
        let bad = || format!("color «{s}» no válido: usa #RRGGBB o #RRGGBBAA");
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let v = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
        match hex.len() {
            6 => Ok(Self::hex(v)),
            8 => Ok(Self::hex_alpha(v)),
            _ => Err(bad()),
        }
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        if a == 255 { write!(f, "#{r:02X}{g:02X}{b:02X}") } else { write!(f, "#{r:02X}{g:02X}{b:02X}{a:02X}") }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        assert_eq!(Rgba::parse("#4CC2FF").unwrap(), Rgba([0x4c, 0xc2, 0xff, 255]));
        assert_eq!(Rgba::parse("#4cc2ff33").unwrap(), Rgba([0x4c, 0xc2, 0xff, 0x33]));
        assert_eq!(Rgba([1, 2, 3, 255]).to_string(), "#010203");
        assert!(Rgba::parse("4CC2FF").is_err());
        assert!(Rgba::parse("#12345").is_err());
        assert!(Rgba::parse("#GGGGGG").is_err());
    }
}
