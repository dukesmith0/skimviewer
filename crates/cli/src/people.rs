//! Answers as text, for people. Scripts and assistants get the same as JSON.

use serde_json::{Map, Value};
use skimview_core::annotate::number;

/// What every answer says. People see the units beside the numbers, and what is wrong as warnings.
const SKIPPED: [&str; 5] = ["schema", "hash", "units", "warnings", "failed_faces"];

pub fn text(facts: &Value) -> String {
    let mut out = String::new();
    let units = facts["units"].as_str().unwrap_or("");
    // The limits of a check are in the unit of what is checked.
    let mut facts = facts.clone();
    if let Some(value) = facts["value"].as_str().map(String::from) {
        for name in ["measured", "min", "max"] {
            if let Some(number) = facts.get_mut(name) {
                *number = plain(&value, number, units).into();
            }
        }
    }
    let fields = facts.as_object().into_iter().flatten().filter(|(name, _)| !SKIPPED.contains(&name.as_str()));
    block(fields, units, 0, &mut out);
    out.trim_end().into()
}

fn block<'a>(fields: impl IntoIterator<Item = (&'a String, &'a Value)>, units: &str, indent: usize, out: &mut String) {
    for (name, value) in fields {
        let label = label(name);
        match value {
            Value::Object(fields) => {
                *out += &format!("{:indent$}{label}\n", "");
                block(fields, units, indent + 2, out);
            }
            Value::Array(list) if list.first().is_some_and(Value::is_object) => {
                *out += &format!("{:indent$}{label}\n", "");
                for entry in list.iter().filter_map(Value::as_object) {
                    let (lists, rest): (Vec<_>, Vec<_>) = entry.iter().partition(|(_, v)| v.as_array().and_then(|l| l.first()).is_some_and(Value::is_object));
                    *out += &format!("{:indent$}  {}\n", "", line(&rest.into_iter().map(|(k, v)| (k.clone(), v.clone())).collect(), units));
                    block(lists, units, indent + 4, out);
                }
            }
            _ => *out += &format!("{:indent$}{label:<18}{}\n", "", plain(name, value, units)),
        }
    }
}

/// One entry of a list, with its ID in front.
fn line(fields: &Map<String, Value>, units: &str) -> String {
    let mut out: Vec<String> = ["id", "ids"].iter().filter_map(|k| fields.get(*k)).map(|v| format!("{:<10}", plain("", v, units))).collect();
    out.extend(fields.iter().filter(|(k, _)| !matches!(k.as_str(), "id" | "ids")).map(|(k, v)| format!("{} {}", label(k), plain(k, v, units))));
    out.join("  ")
}

fn plain(name: &str, value: &Value, units: &str) -> String {
    let one = |value: &Value| match value {
        Value::String(text) => clean(text),
        Value::Number(n) => number(n.as_f64().unwrap_or(f64::NAN), 6),
        Value::Object(fields) => line(fields, units),
        other => other.to_string(),
    };
    match value {
        Value::Array(list) => list.iter().map(one).collect::<Vec<_>>().join(if name == "size" { " x " } else { ", " }) + &unit(name, units),
        Value::Number(_) => one(value) + &unit(name, units),
        _ => one(value),
    }
}

/// Names and values come from the file. Control characters in them could rewrite the terminal, and line breaks forge lines.
fn clean(text: &str) -> String {
    text.replace(char::is_control, " ")
}

fn label(name: &str) -> String {
    if name == "more_at" {
        return "more places".into();
    }
    clean(name.trim_end_matches("_degrees").trim_end_matches("_kg")).replace('_', " ")
}

fn unit(name: &str, units: &str) -> String {
    let last = name.rsplit('_').next().unwrap_or("");
    match last {
        "degrees" => "°".into(),
        "area" => format!(" {units}²"),
        "volume" => format!(" {units}³"),
        "kg" => " kg".into(),
        "size" | "low" | "middle" | "at" | "min" | "max" | "depth" | "width" | "leg" | "point" | "start" | "end" | "x" | "y" | "z" | "center" | "length" | "distance" | "radius" | "diameter" | "mass" | "axis" | "plane" if !matches!(name, "axis" | "more_at") => format!(" {units}"),
        "from" | "to" if name == last => format!(" {units}"), // and not next_from
        _ => String::new(),
    }
}

/// What people have to know before they trust the answer. `how` to get what the file hides, unless somebody chose the bodies.
pub fn complaints(facts: &Value, how: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    match facts["failed_faces"]["count"].as_u64() {
        None => {}
        Some(1) => out.push("warning: 1 face could not be displayed".into()),
        Some(n) => out.push(format!("warning: {n} faces could not be displayed")),
    }
    out.extend(facts["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|w| format!("warning: {w}")));
    if let Some(ids) = facts["section"]["left_open"].as_str() {
        out.push(format!("warning: the cut is not filled, because the surface has holes: {ids}"));
    }
    if let (Some(how), Some(ids)) = (how, facts["hidden_in_file"].as_str()) {
        out.push(format!("note: hidden in the file, and left out: {ids}. {how}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_get_their_units_and_names_cannot_forge_lines() {
        let facts = json!({ "units": "mm", "hash": "x", "area": 2.5, "angle_degrees": 90, "size": [1, 2, 3], "faces": [{ "id": "b1.f1", "name": "a\nb\u{1b}[2J", "axis": [0, 0, 1] }], "file": { "unit": "inch" } });
        let expected = "angle             90°\narea              2.5 mm²\nfaces\n  b1.f1       axis 0, 0, 1  name a b [2J\nfile\n  unit              inch\nsize              1 x 2 x 3 mm";
        assert_eq!(text(&facts), expected);
    }

    /// The names of custom properties are written by whoever made the file, as their values are.
    #[test]
    fn a_name_cannot_forge_lines_either() {
        let forged = json!({ "\u{1b}[2J\nresult pass": "x" });
        let facts = json!({ "list": [{ "properties": forged }], "properties": forged });
        let expected = "list\n  properties  [2J result pass x\nproperties\n   [2J result pass  x";
        assert_eq!(text(&facts), expected);
    }

    /// What changed in a body is more than fits into its line.
    #[test]
    fn lists_in_a_list_have_lines_of_their_own() {
        let moved = json!({ "count": 6, "distance": 3, "from": [[0, 47.5, 40], [1, 2, 3]], "more_at": 4 });
        let facts = json!({ "units": "mm", "list": [{ "features_moved": [moved, { "and_more": 2 }], "new": "b1", "old": "b1" }, { "new": "b2" }], "next_from": 3 });
        let expected = "list\n  new b1  old b1\n    features moved\n      count 6  distance 3 mm  from [0,47.5,40], [1,2,3] mm  more places 4\n      and more 2\n  new b2\nnext from         3";
        assert_eq!(text(&facts), expected);
    }

    #[test]
    fn what_a_picture_leaves_out_is_said() {
        let facts = json!({ "hidden_in_file": "b4, b7", "section": { "left_open": "b2" }, "failed_faces": { "count": 3 }, "warnings": ["3 open edges"] });
        assert_eq!(complaints(&facts, Some("Show them with --isolate")).len(), 4);
        assert_eq!(complaints(&facts, None).len(), 3);
        assert!(complaints(&json!({ "visible": "b1" }), Some("Show them with --isolate")).is_empty());
    }
}
