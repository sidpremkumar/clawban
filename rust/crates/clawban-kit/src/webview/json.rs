//! Reads what a script handed over (strings, numbers, booleans, arrays and dictionaries) as JSON.

use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSDictionary, NSNull, NSNumber, NSString};
use serde_json::{Map, Number, Value};

/// Nothing the runtime posts is deeper than this; a page may post anything.
const MAX_DEPTH: usize = 32;

/// `None` for a value JSON has no form for, such as a date or NaN, and for one nested too deeply.
pub(super) fn from_object(object: &AnyObject) -> Option<Value> {
    read(object, MAX_DEPTH)
}

fn read(object: &AnyObject, depth: usize) -> Option<Value> {
    if let Some(text) = object.downcast_ref::<NSString>() {
        return Some(Value::String(text.to_string()));
    }
    if let Some(number) = object.downcast_ref::<NSNumber>() {
        return read_number(number);
    }
    if object.downcast_ref::<NSNull>().is_some() {
        return Some(Value::Null);
    }
    let depth = depth.checked_sub(1)?;
    if let Some(array) = object.downcast_ref::<NSArray>() {
        return array
            .iter()
            .map(|item| read(&item, depth))
            .collect::<Option<Vec<_>>>()
            .map(Value::Array);
    }
    let (keys, values) = object.downcast_ref::<NSDictionary>()?.to_vecs();
    let entries = keys.iter().zip(&values).map(|(key, value)| {
        let key = key.downcast_ref::<NSString>()?.to_string();
        Some((key, read(value, depth)?))
    });
    entries.collect::<Option<Map<_, _>>>().map(Value::Object)
}

fn read_number(number: &NSNumber) -> Option<Value> {
    /// The largest integer a script's number holds exactly.
    const EXACT: f64 = 9_007_199_254_740_991.0;
    // A script's `true` arrives as a `char` number, which no script's number does.
    if matches!(
        number.encoding(),
        objc2::Encoding::Char | objc2::Encoding::Bool
    ) {
        return Some(Value::Bool(number.as_bool()));
    }
    let value = number.as_f64();
    // Scripts have one number type; whole ones are read as integers so they fit integer fields.
    if value.fract() == 0.0 && value.abs() <= EXACT {
        return Some(Value::from(value as i64));
    }
    Number::from_f64(value).map(Value::Number)
}

#[cfg(test)]
mod tests {
    use objc2::rc::Retained;
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_what_scripts_post() {
        let text = NSString::from_str("open");
        let whole = NSNumber::new_f64(3.0);
        let half = NSNumber::new_f64(0.5);
        let yes = NSNumber::new_bool(true);
        let items: [&AnyObject; 4] = [&text, &whole, &half, &yes];
        let array = NSArray::from_slice(&items);
        assert_eq!(from_object(&array), Some(json!(["open", 3, 0.5, true])));

        let keys = [&*text];
        let map = NSDictionary::from_slices(&keys, &[&*array]);
        assert_eq!(
            from_object(&map),
            Some(json!({"open": ["open", 3, 0.5, true]}))
        );
        assert_eq!(from_object(&NSNull::null()), Some(Value::Null));
    }

    #[test]
    fn refuses_what_json_cannot_hold() {
        assert_eq!(from_object(&NSNumber::new_f64(f64::NAN)), None);
        let mut nested: Retained<NSArray> = NSArray::new();
        for _ in 0..MAX_DEPTH {
            let inner: &AnyObject = &nested;
            nested = NSArray::from_slice(&[inner]);
        }
        assert_eq!(from_object(&nested), None);
    }
}
