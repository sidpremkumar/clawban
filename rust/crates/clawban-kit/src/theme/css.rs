//! Parses the CSS colours themes are written in: `#hex`, `oklch()`, `rgb()` and `hsl()`.

use std::f64::consts::PI;

use super::ThemeColor;

impl ThemeColor {
    /// `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `oklch(..)`, `rgb(..)`, `rgba(..)`, `hsl(..)` or `hsla(..)`. `None` for
    /// anything else.
    pub fn parse(css: &str) -> Option<Self> {
        let css = css.trim().to_lowercase();
        if let Some(digits) = css.strip_prefix('#') {
            return hex(digits);
        }
        let (name, body) = css.strip_suffix(')')?.split_once('(')?;
        match name {
            "oklch" => oklch(body),
            "rgb" | "rgba" => rgb(body),
            "hsl" | "hsla" => hsl(body),
            _ => None,
        }
    }
}

fn hex(digits: &str) -> Option<ThemeColor> {
    // `from_str_radix` takes a sign, which isn't a digit here.
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let width = match digits.len() {
        3 | 4 => 1,
        6 | 8 => 2,
        _ => return None,
    };
    let part = |index: usize| {
        let value = u8::from_str_radix(digits.get(index * width..(index + 1) * width)?, 16).ok()?;
        Some(f64::from(if width == 1 { value * 17 } else { value }) / 255.0)
    };
    let alpha = if digits.len() == 4 * width {
        part(3)?
    } else {
        1.0
    };
    Some(ThemeColor::rgba(part(0)?, part(1)?, part(2)?, alpha))
}

fn oklch(body: &str) -> Option<ThemeColor> {
    let ([l, c, h], alpha) = channels(body)?;
    let (l, c, h) = (
        number(l, 1.0, 1.0)?,
        number(c, 0.4, 1.0)?,
        degrees(h)?.to_radians(),
    );
    let (a, b) = (c * h.cos(), c * h.sin());
    let long = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let medium = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let short = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let encode = |linear: f64| {
        let linear = linear.clamp(0.0, 1.0);
        if linear <= 0.0031308 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        }
    };
    Some(ThemeColor::rgba(
        encode(4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short),
        encode(-1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short),
        encode(-0.0041960863 * long - 0.7034186147 * medium + 1.7076147010 * short),
        alpha,
    ))
}

fn rgb(body: &str) -> Option<ThemeColor> {
    let ([r, g, b], alpha) = channels(body)?;
    let part = |token| number(token, 1.0, 1.0 / 255.0);
    Some(ThemeColor::rgba(part(r)?, part(g)?, part(b)?, alpha))
}

fn hsl(body: &str) -> Option<ThemeColor> {
    let ([h, s, l], alpha) = channels(body)?;
    let (h, s, l) = (
        degrees(h)?.rem_euclid(360.0),
        number(s, 1.0, 1.0)?,
        number(l, 1.0, 1.0)?,
    );
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let second = chroma * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let base = l - chroma / 2.0;
    let (r, g, b) = match (h / 60.0) as u8 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    Some(ThemeColor::rgba(r + base, g + base, b + base, alpha))
}

/// The three channels and the opacity, from `a b c`, `a, b, c`, `a b c / d` or `a, b, c, d`. An opacity that doesn't
/// parse counts as opaque.
fn channels(body: &str) -> Option<([&str; 3], f64)> {
    let (colour, slash) = match body.split_once('/') {
        Some((colour, alpha)) => (colour, fraction(alpha.trim())),
        None => (body, None),
    };
    let tokens: Vec<&str> = colour
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|token| !token.is_empty())
        .collect();
    match (tokens.as_slice(), slash) {
        (&[a, b, c], alpha) => Some(([a, b, c], alpha.unwrap_or(1.0))),
        (&[a, b, c, d], None) => Some(([a, b, c], fraction(d).unwrap_or(1.0))),
        _ => None,
    }
}

fn fraction(token: &str) -> Option<f64> {
    number(token, 1.0, 1.0)
}

/// A percentage of `whole`, or a plain number times `unit`.
fn number(token: &str, whole: f64, unit: f64) -> Option<f64> {
    match token.strip_suffix('%') {
        Some(percent) => Some(finite(percent)? / 100.0 * whole),
        None => Some(finite(token)? * unit),
    }
}

fn finite(token: &str) -> Option<f64> {
    token.parse().ok().filter(|value: &f64| value.is_finite())
}

fn degrees(token: &str) -> Option<f64> {
    if token == "none" {
        return Some(0.0);
    }
    // "grad" before "rad", which it ends with.
    for (unit, scale) in [
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / PI),
        ("turn", 360.0),
    ] {
        if let Some(angle) = token.strip_suffix(unit) {
            return Some(finite(angle)? * scale);
        }
    }
    finite(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn css(raw: &str) -> Option<String> {
        ThemeColor::parse(raw).map(ThemeColor::css)
    }

    fn alpha(raw: &str) -> f64 {
        ThemeColor::parse(raw).unwrap().a
    }

    #[test]
    fn parses_hex_and_functions() {
        assert_eq!(css("#1d1929").as_deref(), Some("#1D1929"));
        assert_eq!(css("#abc").as_deref(), Some("#AABBCC"));
        assert!((alpha("#ff008880") - 128.0 / 255.0).abs() < 0.01);
        assert_eq!(css("rgb(29, 25, 41)").as_deref(), Some("#1D1929"));
        assert!((alpha("rgba(29, 25, 41, 0.5)") - 0.5).abs() < 0.01);
        assert_eq!(css("hsl(270 100% 50%)").as_deref(), Some("#8000FF"));
        assert_eq!(css("not-a-color"), None);
        assert_eq!(css(""), None);
    }

    #[test]
    fn oklch_matches_t3s_iris_exactly() {
        let canvas = "oklch(0.225975 0.031062 293.741)";
        assert_eq!(css(canvas).as_deref(), Some("#1D1929"));
        let accent = ThemeColor::parse("oklch(0.671712 0.169136 293.929)").unwrap();
        assert_eq!(accent.css(), "#9D7DF2");
        let half = ThemeColor::parse("oklch(67.1712% 0.169136 293.929 / 50%)").unwrap();
        assert!((half.a - 0.5).abs() < 0.01);
        assert!((half.r - accent.r).abs() < 0.02);
    }

    #[test]
    fn angles_come_in_every_css_unit() {
        for angle in ["180", "180deg", "200grad", "0.5turn", "3.14159265rad"] {
            assert_eq!(
                css(&format!("hsl({angle} 100% 50%)")).as_deref(),
                Some("#00FFFF"),
                "{angle}"
            );
        }
    }

    #[test]
    fn what_only_looks_like_a_colour_is_refused() {
        for raw in [
            "#+1f",
            "#12345",
            "#ééé",
            "rgb(1 2)",
            "rgb(1 2 3",
            "rgb(nan 0 0)",
            "rgb(1 2 3 4 5)",
            "red'\"<script>",
        ] {
            assert_eq!(css(raw), None, "{raw}");
        }
    }
}
