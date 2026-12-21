//! Colours stored on boards and labels.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

/// The text wasn't `#RGB` or `#RRGGBB`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a hex colour")]
pub struct InvalidColor(String);

/// A colour written as CSS hex. Reads `#RGB` or `#RRGGBB`, with or without `#`; always prints `#RRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HexColor {
    /// Red, green and blue.
    pub rgb: [u8; 3],
}

impl HexColor {
    /// The colour `raw` names, or `None` when it isn't one.
    pub fn parse(raw: &str) -> Option<Self> {
        let text = raw.trim();
        let text = text.strip_prefix('#').unwrap_or(text);
        let digits = text
            .chars()
            .map(|c| c.to_digit(16))
            .collect::<Option<Vec<_>>>()?;
        let digits = match digits.len() {
            3 => digits.iter().flat_map(|d| [*d, *d]).collect(),
            6 => digits,
            _ => return None,
        };
        let mut rgb = [0; 3];
        for (slot, [high, low]) in rgb.iter_mut().zip(digits.as_chunks::<2>().0) {
            *slot = u8::try_from(high * 16 + low).ok()?;
        }
        Some(Self { rgb })
    }

    /// Reads an optional colour, treating text that isn't one as no colour rather than a broken file.
    pub(crate) fn lenient<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Self>, D::Error> {
        Ok(Option::<String>::deserialize(deserializer)?.and_then(|s| Self::parse(&s)))
    }
}

impl fmt::Display for HexColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.rgb;
        write!(f, "#{r:02X}{g:02X}{b:02X}")
    }
}

impl TryFrom<String> for HexColor {
    type Error = InvalidColor;
    fn try_from(raw: String) -> Result<Self, InvalidColor> {
        Self::parse(&raw).ok_or(InvalidColor(raw))
    }
}

impl From<HexColor> for String {
    fn from(color: HexColor) -> Self {
        color.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // StatusColorTests
    #[test]
    fn hex_normalization_and_color_round_trip() {
        let normalize = |s: &str| HexColor::parse(s).map(|c| c.to_string());
        assert_eq!(normalize("#f2c94c").as_deref(), Some("#F2C94C"));
        assert_eq!(normalize("  5e6ad2 ").as_deref(), Some("#5E6AD2"));
        assert_eq!(normalize("#0f8").as_deref(), Some("#00FF88"));
        assert_eq!(normalize("abc").as_deref(), Some("#AABBCC"));
        for bad in ["", "   ", "#12345", "#ZZZZZZ", "not-a-color"] {
            assert_eq!(normalize(bad), None, "{bad}");
        }
        assert_eq!(HexColor::parse("#26b5ce").unwrap().rgb, [0x26, 0xB5, 0xCE]);
        assert_eq!(HexColor::parse("#0f8").unwrap().rgb, [0, 0xFF, 0x88]);
    }
}
