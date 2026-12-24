//! Keeps answers short, because everything in them costs an assistant attention.

use crate::annotate::number;
use crate::model::Id;
use serde_json::Value;
use std::fmt::Write;

/// Longer ones are cut.
const LONGEST_TEXT: usize = 200;

/// Drops empty fields, cuts long texts, and rounds numbers to this many digits after the point.
pub fn shorten(value: &mut Value, decimals: usize) {
    match value {
        Value::Number(n) if n.is_f64() => {
            let v = rounded(n.as_f64().expect("it is one"), decimals);
            *value = if v.fract() == 0. && v.abs() < 1e15 { (v as i64).into() } else { v.into() };
        }
        Value::String(text) => *text = cut(text, LONGEST_TEXT),
        Value::Array(list) => list.iter_mut().for_each(|v| shorten(v, decimals)),
        Value::Object(fields) => {
            fields.retain(|_, v| !v.is_null() && v != "" && v.as_object().is_none_or(|o| !o.is_empty()));
            fields.values_mut().for_each(|v| shorten(v, decimals));
        }
        _ => {}
    }
}

/// 50.0000002 is 50.
pub fn rounded(value: f64, decimals: usize) -> f64 {
    number(value, decimals).parse().unwrap_or(value)
}

pub fn cut(text: &str, letters: usize) -> String {
    match text.char_indices().nth(letters) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

/// "b1-b4, b9" or "b2.f1-f6, b2.f9", from IDs in order. Bodies and faces are not mixed.
pub fn ranges(ids: &[Id]) -> String {
    const MOST: usize = 20;
    let next = |a: &Id, b: &Id| match (*a, *b) {
        (Id::Body(a), Id::Body(b)) => a + 1 == b,
        (Id::Face(a, f), Id::Face(b, g)) => a == b && f + 1 == g,
        _ => false,
    };
    let mut out = String::new();
    let mut named = 0;
    for (i, run) in ids.chunk_by(next).enumerate() {
        if i == MOST {
            write!(out, " and {} more", ids.len() - named).expect("a string takes everything");
            break;
        }
        named += run.len();
        write!(out, "{}{}", if i > 0 { ", " } else { "" }, run[0]).expect("a string takes everything");
        match run[run.len() - 1] {
            last if run.len() == 1 => debug_assert_eq!(last, run[0]),
            Id::Face(_, f) => write!(out, "-f{}", f + 1).expect("a string takes everything"),
            last => write!(out, "-{last}").expect("a string takes everything"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_are_as_short_as_they_may_be() {
        let mut value = json!([50.0000002, 2517.18395, -0.70712345, 1.2e-17, 0.00001234567, 1e300, 3, -0.0]);
        shorten(&mut value, 3);
        assert_eq!(value.to_string(), "[50,2517.184,-0.707,0,0.00001235,1e+300,3,0]");
        let mut value = json!([628.31853071, 0.1 + 0.2, 33.3333333333]);
        shorten(&mut value, 6);
        assert_eq!(value.to_string(), "[628.318531,0.3,33.333333]");
    }

    #[test]
    fn long_answers_are_cut() {
        let mut value = json!({"name": "ä".repeat(1000), "none": null, "empty": "", "no": {}, "zero": 0, "off": false});
        shorten(&mut value, 3);
        assert_eq!(value["name"].as_str().unwrap().chars().count(), LONGEST_TEXT + 1);
        assert_eq!(value.as_object().unwrap().len(), 3);
    }

    #[test]
    fn neighbors_are_named_together() {
        let bodies = |numbers: &[u32]| numbers.iter().map(|&n| Id::Body(n)).collect::<Vec<_>>();
        assert_eq!(ranges(&bodies(&[0, 1, 2, 3, 8, 10, 11])), "b1-b4, b9, b11-b12");
        assert_eq!(ranges(&[Id::Face(1, 0), Id::Face(1, 1), Id::Face(1, 2), Id::Face(2, 3)]), "b2.f1-f3, b3.f4");
        assert_eq!(ranges(&[]), "");
        assert!(ranges(&(0..100).map(|n| Id::Body(n * 2)).collect::<Vec<_>>()).ends_with("b39 and 80 more"));
    }
}
