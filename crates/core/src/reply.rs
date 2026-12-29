//! Keeps answers short, because everything in them costs an assistant attention.

use crate::annotate::number;
use crate::model::Id;
use serde_json::Value;
use std::fmt::Write;

/// Longer ones are cut.
const LONGEST_TEXT: usize = 200;
/// What the file says in words was asked for, and its last sentence is often the important one.
pub const LONGEST_METADATA: usize = 2000;

/// Drops empty fields, cuts long texts, and rounds numbers to this many digits after the point.
pub fn shorten(value: &mut Value, decimals: usize) {
    shorten_to(value, decimals, LONGEST_TEXT);
}

/// The same, with texts of up to this many letters.
pub fn shorten_to(value: &mut Value, decimals: usize, letters: usize) {
    match value {
        Value::Number(n) if n.is_f64() => {
            let v = rounded(n.as_f64().expect("it is one"), decimals);
            *value = if v.fract() == 0. && v.abs() < 1e15 { (v as i64).into() } else { v.into() };
        }
        Value::String(text) => *text = cut(text, letters),
        Value::Array(list) => list.iter_mut().for_each(|v| shorten_to(v, decimals, letters)),
        Value::Object(fields) => {
            fields.retain(|_, v| !v.is_null() && v != "" && v.as_object().is_none_or(|o| !o.is_empty()));
            fields.values_mut().for_each(|v| shorten_to(v, decimals, letters));
        }
        _ => {}
    }
}

/// 50.0000002 is 50.
pub fn rounded(value: f64, decimals: usize) -> f64 {
    number(value, decimals).parse().unwrap_or(value)
}

/// Seven digits that count. Even an exact value is not always good for more.
pub fn short(value: f64) -> f64 {
    rounded(value, (6 - value.abs().log10().floor().clamp(-9., 6.) as i32) as usize)
}

/// Leaves only these fields in each entry of a list, and what says how good they are or that some are missing.
pub fn only(facts: &mut Value, fields: &[&str]) {
    let asked = |name: &str| fields.contains(&name);
    let stays = |name: &str| {
        asked(name)
            || matches!(name, "basis" | "count" | "failed_faces" | "problem" | "hidden_in_file")
            || name.strip_suffix("_basis").or(name.strip_prefix("more_")).is_some_and(asked)
            || name == "size_basis" && asked("middle") // both come from the same box
    };
    for list in ["list", "faces"] {
        let Some(entries) = facts.get_mut(list).and_then(Value::as_array_mut) else { continue };
        entries.iter_mut().filter_map(Value::as_object_mut).for_each(|entry| entry.retain(|name, _| stays(name)));
        let basis = entries.first().and_then(|entry| entry.get("basis")).cloned();
        if let Some(basis) = basis.filter(|basis| !asked("basis") && entries.iter().all(|entry| entry.get("basis") == Some(basis))) {
            // The same for all of them, so the list says it once.
            entries.iter_mut().filter_map(Value::as_object_mut).for_each(|entry| drop(entry.remove("basis")));
            facts["basis"] = basis;
        }
    }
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
    const LONGEST: usize = LONGEST_TEXT - 40; // so that the end, which says what is missing, is never cut off
    let next = |a: &Id, b: &Id| match (*a, *b) {
        (Id::Body(a), Id::Body(b)) => a + 1 == b,
        (Id::Face(a, f), Id::Face(b, g)) => a == b && f + 1 == g,
        _ => false,
    };
    let mut out = String::new();
    let mut named = 0;
    for (i, run) in ids.chunk_by(next).enumerate() {
        if i == MOST || out.len() > LONGEST {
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

/// The other way round: "b3", or some in a row as `ranges` writes them, such as "b1-b4" or "b2.f1-f6".
pub fn several(text: &str) -> Result<Vec<Id>, String> {
    const MOST: u32 = 100_000; // two short numbers must not ask for all of the memory
    let Some((first, last)) = text.split_once('-') else { return Ok(vec![text.parse()?]) };
    let first: Id = first.parse()?;
    let last: Id = if last.starts_with('f') { format!("b{}.{last}", first.body() + 1).parse()? } else { last.parse()? };
    let (from, to) = match (first, last) {
        (Id::Body(a), Id::Body(b)) => (a, b),
        (Id::Face(a, f), Id::Face(b, g)) if a == b => (f, g),
        _ => return Err(format!("\"{text}\" is not a range. Ranges look like b1-b4 or b2.f1-f6")),
    };
    if to < from || to - from >= MOST {
        return Err(format!("\"{text}\" goes from a higher to a lower number, or is too long"));
    }
    Ok((from..=to).map(|n| if let Id::Face(b, _) = first { Id::Face(b, n) } else { Id::Body(n) }).collect())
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
        assert_eq!([6e6, 12_345_678.9, 1234.56789, -0.000123456789, 0.].map(short), [6e6, 12_345_679., 1234.568, -0.0001234568, 0.]);
    }

    #[test]
    fn long_answers_are_cut() {
        let mut value = json!({"name": "ä".repeat(1000), "none": null, "empty": "", "no": {}, "zero": 0, "off": false});
        shorten(&mut value, 3);
        assert_eq!(value["name"].as_str().unwrap().chars().count(), LONGEST_TEXT + 1);
        assert_eq!(value.as_object().unwrap().len(), 3);
    }

    #[test]
    fn what_a_list_cannot_be_trusted_with_stays_in_it() {
        let good = json!({"id": "b1.f1", "area": 2, "radius": 1});
        let bad = json!({"id": "b1.f2", "area": 2, "area_basis": "sampled", "radius": 1, "basis": "fitted", "problem": "could not be displayed"});
        let mut facts = json!({"basis": "exact", "count": 2, "failed_faces": {"count": 1, "ids": "b1.f2"}, "faces": [good, bad]});
        let whole = facts.clone();
        only(&mut facts, &["radius"]);
        assert_eq!(facts["faces"], json!([{"radius": 1}, {"radius": 1, "basis": "fitted", "problem": "could not be displayed"}]));
        assert_eq!((&facts["basis"], &facts["count"], &facts["failed_faces"]), (&whole["basis"], &whole["count"], &whole["failed_faces"]));
        let mut facts = whole.clone();
        only(&mut facts, &["area"]);
        assert_eq!(facts["faces"][1]["area_basis"], "sampled");
        let fitted = json!({"basis": "exact", "faces": [{"id": "b1.f1", "basis": "fitted", "radius": 1}, {"id": "b1.f2", "basis": "fitted", "radius": 1}]});
        let (mut once, mut each) = (fitted.clone(), fitted);
        only(&mut once, &["id"]);
        only(&mut each, &["id", "basis"]);
        assert_eq!(once, json!({"basis": "fitted", "faces": [{"id": "b1.f1"}, {"id": "b1.f2"}]}));
        assert_eq!(each, json!({"basis": "exact", "faces": [{"id": "b1.f1", "basis": "fitted"}, {"id": "b1.f2", "basis": "fitted"}]}));
        let mut parts = json!({"list": [{"ids": "b1", "name": "a", "failed_faces": 2, "properties": {"a": 1}, "more_properties": 5}]});
        only(&mut parts, &["ids", "properties"]);
        assert_eq!(parts["list"], json!([{"ids": "b1", "failed_faces": 2, "properties": {"a": 1}, "more_properties": 5}]));
        let mut round = json!({"list": [{"id": "b3", "size": [13, 13, 5], "middle": [0, 0, -20], "size_basis": "sampled", "area": 1018, "basis": "exact"}]});
        only(&mut round, &["id", "middle"]);
        assert_eq!(round, json!({"basis": "exact", "list": [{"id": "b3", "middle": [0, 0, -20], "size_basis": "sampled"}]}));
        let mut holes = json!({"list": [{"count": 6, "at": [[0, 0, 0], [1, 0, 0], [2, 0, 0]], "more_at": 3, "diameter": 7}]});
        let mut places = holes.clone();
        only(&mut places, &["at"]);
        assert_eq!(places["list"], json!([{"count": 6, "at": [[0, 0, 0], [1, 0, 0], [2, 0, 0]], "more_at": 3}]));
        only(&mut holes, &["diameter"]);
        assert_eq!(holes["list"], json!([{"count": 6, "diameter": 7}]), "one entry stands for all equal ones");
        let mut hidden = json!({"list": [{"id": "b1", "hidden_in_file": true, "volume": 8}]});
        only(&mut hidden, &["id"]);
        assert_eq!(hidden["list"], json!([{"id": "b1", "hidden_in_file": true}]));
    }

    #[test]
    fn neighbors_are_named_together() {
        let bodies = |numbers: &[u32]| numbers.iter().map(|&n| Id::Body(n)).collect::<Vec<_>>();
        assert_eq!(ranges(&bodies(&[0, 1, 2, 3, 8, 10, 11])), "b1-b4, b9, b11-b12");
        assert_eq!(ranges(&[Id::Face(1, 0), Id::Face(1, 1), Id::Face(1, 2), Id::Face(2, 3)]), "b2.f1-f3, b3.f4");
        assert_eq!(ranges(&[]), "");
        for text in ["b1-b4", "b2.f1-f3", "b9", "b2.f7", "b1.e3"] {
            assert_eq!(ranges(&several(text).unwrap()), text);
        }
        for bad in ["b4-b1", "b1-b2.f3", "b1.f1-b2.f3", "b1-b4000000000", "b1.e1-e3", "b1-", "-b1", "b1-b2-b3", "f1-f2"] {
            assert!(several(bad).is_err(), "{bad}");
        }
        assert!(ranges(&(0..100).map(|n| Id::Body(n * 2)).collect::<Vec<_>>()).ends_with("b39 and 80 more"));
        let long = ranges(&(0..100).map(|n| Id::Face(12_344, 1_000_000 + n * 2)).collect::<Vec<_>>());
        assert!(long.ends_with(" more") && long.len() < LONGEST_TEXT, "{long}");
    }
}
