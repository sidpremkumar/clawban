//! Pure UTC date/time parsing for OpenSSL `notAfter` and ISO-8601 / RFC-3339 timestamps.

/// Days since Unix epoch (1970-01-01) for a Gregorian civil date.
/// Howard Hinnant's `days_from_civil` algorithm.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

fn unix_secs(year: i64, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + i64::from(hour) * 3_600 + i64::from(min) * 60 + i64::from(sec))
}

/// Parse OpenSSL `x509 -enddate` format, e.g. `"Dec 23 21:20:00 2026 GMT"` or `"May  5 01:02:03 2027 GMT"`.
pub fn parse_openssl_gmt(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() != 5 || parts[4] != "GMT" {
        return None;
    }
    let month = match parts[0] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let day: u32 = parts[1].parse().ok()?;
    let mut hms = parts[2].split(':');
    let hour: u32 = hms.next()?.parse().ok()?;
    let min: u32 = hms.next()?.parse().ok()?;
    let sec: u32 = hms.next()?.parse().ok()?;
    if hms.next().is_some() {
        return None;
    }
    let year: i64 = parts[3].parse().ok()?;
    unix_secs(year, month, day, hour, min, sec)
}

/// Parse an ISO-8601 / RFC-3339 timestamp with `Z` or `±HH:MM` offset (optional fractional seconds),
/// e.g. `"2027-01-15T12:34:56.000+00:00"` or `"2027-01-15T12:34:56Z"`.
pub fn parse_rfc3339(text: &str) -> Option<i64> {
    let s = text.trim();
    let (date_part, rest) = s.split_once('T').or_else(|| s.split_once('t'))?;
    let mut d = date_part.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    if d.next().is_some() {
        return None;
    }

    let (time_part, offset_secs): (&str, i64) = if let Some(t) = rest.strip_suffix('Z') {
        (t, 0)
    } else if let Some(t) = rest.strip_suffix('z') {
        (t, 0)
    } else if let Some(idx) = rest.rfind(['+', '-']) {
        let (t, tz) = rest.split_at(idx);
        let sign: i64 = if tz.starts_with('-') { -1 } else { 1 };
        let tz_body = &tz[1..];
        let (oh, om) = if let Some((h, m)) = tz_body.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if tz_body.len() == 4 {
            (
                tz_body[..2].parse::<i64>().ok()?,
                tz_body[2..].parse::<i64>().ok()?,
            )
        } else {
            return None;
        };
        (t, sign * (oh * 3_600 + om * 60))
    } else {
        (rest, 0)
    };

    let hms_part = time_part.split('.').next()?;
    let mut hms = hms_part.split(':');
    let hour: u32 = hms.next()?.parse().ok()?;
    let min: u32 = hms.next()?.parse().ok()?;
    let sec: u32 = hms.next()?.parse().ok()?;
    if hms.next().is_some() {
        return None;
    }

    unix_secs(year, month, day, hour, min, sec).map(|secs| secs - offset_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openssl_gmt_dates() {
        assert_eq!(parse_openssl_gmt("Jan  1 00:00:00 1970 GMT"), Some(0));
        assert_eq!(
            parse_openssl_gmt("Dec 23 21:20:00 2026 GMT"),
            Some(1_798_060_800)
        );
        assert_eq!(
            parse_openssl_gmt("Feb 29 12:30:45 2024 GMT"),
            Some(1_709_209_845)
        );
        assert_eq!(parse_openssl_gmt("bad"), None);
    }

    #[test]
    fn parses_rfc3339_dates() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339("2026-12-23T21:20:00.000+00:00"),
            Some(1_798_060_800)
        );
        assert_eq!(
            parse_rfc3339("2026-12-23T23:20:00+02:00"),
            Some(1_798_060_800)
        );
        assert_eq!(
            parse_rfc3339("2026-12-23T16:20:00-05:00"),
            Some(1_798_060_800)
        );
    }
}
