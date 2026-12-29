//! What one can ask for. The command line and the MCP server read these same fields, so that they cannot drift apart.
//! The comments are the help of both. What the server's instructions say once for all of its tools is `help =`, which only
//! the command line shows.

use clap::Args;
use rmcp::schemars;
use rmcp::schemars::JsonSchema;
use serde::Deserialize;
use skimview_core::camera::VIEWS;
use skimview_core::features::Bend;
use skimview_core::inspect::{FEATURES, GROUPS};
use skimview_core::measure::Item;
use skimview_core::model::{FACE_KINDS, Id, UNITS};
use skimview_core::reply::several;
use skimview_core::shot::Labels;
use std::path::PathBuf;
use std::str::FromStr;

const FILE: &str = "The file: .step, .stp or .stl";
const ITEM: &str = "A body b3, a face b3.f17, an edge b3.e5, a point of an edge (b3.e5.start, .end, .middle or .center), or any point in mm, such as 10,20,30";
const LIMIT: &str = "Entries to list. The default is 20. A list of metadata can end earlier";
const FROM: &str = "The first entry to list, counted from 1";
const STL_UNITS: &str = "For an STL file: what its numbers mean. Only if somebody told you. Lengths are in mm then, and otherwise in file units";

/// The view that shows four in one picture.
pub const FOUR: &str = "four";

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inspect {
    #[arg(help = FILE)]
    pub file: PathBuf,
    /// For an STL file: mm, cm, m or in
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
    /// One group in full: parts, bodies, features, radii, file, or metadata: everything the file says in words, like notes, approvals, revisions, dates, people, materials and custom properties
    #[arg(long, value_name = "GROUP", value_parser = GROUPS)]
    pub expand: Option<String>,
    #[arg(long, value_name = "N", requires = "expand", help = LIMIT)]
    pub limit: Option<usize>,
    #[arg(long, value_name = "N", requires = "expand", help = FROM)]
    pub from: Option<usize>,
    /// With expand: only these fields of each entry, such as ids and name
    #[arg(long, value_name = "NAME,...", value_delimiter = ',', requires = "expand")]
    pub fields: Option<Vec<String>>,
    /// In kg/m³, for the mass. Without it, a density in the file counts
    #[arg(long, value_name = "KG/M3")]
    pub density: Option<f64>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    #[arg(help = "The STEP file, .step or .stp")]
    pub file: PathBuf,
    /// Only in this body, such as b3
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub body: Option<String>,
    /// plane, cylinder, cone, sphere, torus or freeform
    #[arg(long = "type", value_name = "TYPE", value_parser = FACE_KINDS)]
    pub r#type: Option<String>,
    /// Cylinders and spheres with this radius in mm, half of a diameter
    #[arg(long, value_name = "MM", value_parser = radius)]
    pub radius: Option<f64>,
    /// The faces next to this one, with the edges in between and how they meet
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub next_to: Option<String>,
    /// With next_to: only at convex, concave, tangent or unknown edges
    #[arg(long, value_name = "KIND", value_parser = Bend::NAMES, requires = "next_to")]
    pub edge: Option<String>,
    /// hole, fillet, chamfer, pocket or unknown, by rules of geometry. Not with type, radius or next_to
    #[arg(long, value_name = "NAME", value_parser = FEATURES, conflicts_with_all = ["type", "radius", "next_to"])]
    pub feature: Option<String>,
    #[arg(long, value_name = "N", help = "Entries to list. The default is 20")]
    pub limit: Option<usize>,
    #[arg(long, value_name = "N", help = FROM)]
    pub from: Option<usize>,
    /// Only these fields of each entry, such as id and axis_point
    #[arg(long, value_name = "NAME,...", value_delimiter = ',')]
    pub fields: Option<Vec<String>>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    #[arg(help = FILE)]
    pub file: PathBuf,
    /// A body, face, edge or point
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>, help = ITEM)]
    pub item: String,
    /// A second item
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub to: Option<String>,
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Section {
    #[arg(help = FILE)]
    pub file: PathBuf,
    /// A direction x, y, z, and the distance from the origin along it in mm: 0,0,1,25 is z = 25
    #[arg(value_name = "NX,NY,NZ,OFFSET", value_parser = plane, allow_hyphen_values = true)]
    pub plane: [f64; 4],
    /// Only this body, such as b3
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub body: Option<String>,
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
    #[arg(long, value_name = "N", help = "Entries to list. The default is 20")]
    pub limit: Option<usize>,
    #[arg(long, value_name = "N", help = FROM)]
    pub from: Option<usize>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diff {
    /// The file as it was
    pub old: PathBuf,
    /// The file as it is now, of the same type
    pub new: PathBuf,
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
    #[arg(long, value_name = "N", help = "Entries to list. The default is 20")]
    pub limit: Option<usize>,
    #[arg(long, value_name = "N", help = FROM)]
    pub from: Option<usize>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    #[arg(help = FILE)]
    pub file: PathBuf,
    /// A body, face, edge or point. Without it, the whole file
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub item: Option<String>,
    /// A second item
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub to: Option<String>,
    /// diameter, radius, area, length, x_size, y_size, z_size, volume, mass_kg or bodies. Of two items: distance, angle_degrees, axis_distance or plane_distance. Not thickness, which is only sampled
    #[arg(long, value_name = "NAME")]
    pub value: String,
    #[arg(long, value_name = "N", allow_hyphen_values = true, help = "The smallest value allowed. Lengths are in mm")]
    pub min: Option<f64>,
    #[arg(long, value_name = "N", allow_hyphen_values = true, help = "The largest value allowed")]
    pub max: Option<f64>,
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
    /// In kg/m³, for mass_kg
    #[arg(long, value_name = "KG/M3")]
    pub density: Option<f64>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[group(skip)] // it is part of a command with the same name
#[serde(deny_unknown_fields)]
pub struct Render {
    #[arg(help = FILE)]
    pub file: PathBuf,
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0), help = STL_UNITS)]
    pub units: Option<String>,
    /// iso (the default), front, back, left, right, top, bottom, or four: iso, front, top and right in one picture
    #[arg(long, value_name = "NAME", value_parser = VIEWS.iter().map(|v| v.0).chain([FOUR]).collect::<Vec<_>>())]
    pub view: Option<String>,
    /// Instead of a view: azimuth and elevation in degrees (0,0 is the front, 90,0 the right side), or the six numbers of the camera in a reply, to repeat that picture
    #[arg(long, value_name = "AZ,EL", value_parser = camera, allow_hyphen_values = true, conflicts_with = "view")]
    pub camera: Option<Numbers>,
    /// Fill the picture with these bodies, faces or edges, such as b3 or b3.f1-f6
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub fit: Vec<String>,
    /// Enlarge the middle: 2 is twice as large
    #[arg(long, value_name = "N")]
    pub zoom: Option<f64>,
    /// Width and height in pixels: 512, 512 if left out, at most 2048. Small pictures cost fewer tokens
    #[arg(long, value_name = "WxH", value_parser = size, help = "Width and height in pixels. The default is 512x512. Small pictures cost an assistant fewer tokens")]
    pub size: Option<[u32; 2]>,
    /// solid (the default), or transparent to see inside
    #[arg(long, value_name = "NAME", value_parser = ["solid", "transparent"])]
    pub style: Option<String>,
    /// Leave these bodies out, such as b1-b4
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub hide: Vec<String>,
    /// Draw only these bodies, also ones that the file hides
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub isolate: Vec<String>,
    /// Draw these bodies, faces or edges in orange
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub highlight: Vec<String>,
    /// Write IDs on the picture: bodies, faces or none (the default)
    #[arg(long, value_name = "WHAT", value_parser = Labels::NAMES)]
    pub labels: Option<String>,
    /// Draw the box around the model and its three sizes
    #[arg(long)]
    #[serde(default)]
    pub envelope: bool,
    /// Cut the model open with a plane: a direction x, y, z, and its distance from the origin along it in mm. 0,0,1,25 removes the side it points to, everything above z = 25. Look from there
    #[arg(long, value_name = "NX,NY,NZ,OFFSET", value_parser = plane, allow_hyphen_values = true)]
    pub section: Option<[f64; 4]>,
    /// Draw the sharp edges of an STL file
    #[arg(long)]
    #[serde(default)]
    pub stl_edges: bool,
    /// The color behind the model: E9EBED if left out
    #[arg(long, value_name = "RRGGBB", value_parser = |text: &str| hex(text).map(|_| text.to_string()))]
    pub background: Option<String>,
}

pub fn hex(text: &str) -> Result<[u8; 3], String> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let number = Some(digits).filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|d| u32::from_str_radix(d, 16).ok());
    let [_, r, g, b] = number.ok_or("The background is a color of six digits, such as FFFFFF")?.to_be_bytes();
    Ok([r, g, b])
}

/// Two or six of them.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline)]
pub struct Numbers(pub Vec<f64>);

/// So that a slip on the command line is wrong usage, and not a failure after a long wait.
fn checked<T: FromStr>(text: &str) -> Result<String, T::Err> {
    text.parse::<T>().map(|_| text.to_string())
}

fn checked_range(text: &str) -> Result<String, String> {
    several(text).map(|_| text.to_string())
}

fn numbers(text: &str) -> Option<Vec<f64>> {
    text.split(',').map(|t| t.trim().parse().ok().filter(|v: &f64| v.is_finite())).collect()
}

fn camera(text: &str) -> Result<Numbers, String> {
    let camera = Numbers(numbers(text).ok_or(CAMERA)?);
    camera.settings().map(|_| camera)
}

const CAMERA: &str = "use azimuth and elevation, such as 45,30, or the six numbers of the camera in a reply";

impl Numbers {
    /// The direction, and what else the camera in a reply says.
    pub fn settings(&self) -> Result<([f64; 2], Option<[f64; 6]>), String> {
        let six = <[f64; 6]>::try_from(&self.0[..]).ok();
        let two = six.map(|[a, e, ..]| [a, e]).or(self.0[..].try_into().ok()).filter(|_| self.0.iter().all(|v| v.is_finite())).ok_or(CAMERA)?;
        if two[1].abs() > 90. {
            return Err("the elevation goes from -90 to 90 degrees".into());
        }
        if six.is_some_and(|s| s[5] <= 0.) {
            return Err("the last number of the camera is the height of the picture, and must be above 0".into());
        }
        Ok((two, six))
    }
}

fn radius(text: &str) -> Result<f64, String> {
    text.parse().ok().filter(|r: &f64| *r > 0.).ok_or_else(|| NO_RADIUS.into())
}

pub const NO_RADIUS: &str = "a radius is a number above 0, in mm";

fn plane(text: &str) -> Result<[f64; 4], String> {
    let [x, y, z, offset] = numbers(text).and_then(|n| n.try_into().ok()).ok_or("use four numbers, such as 0,0,1,25")?;
    skimview_core::section::Section::new([x, y, z], offset).ok_or(NO_DIRECTION)?;
    Ok([x, y, z, offset])
}

pub const NO_DIRECTION: &str = "the first three numbers of a section are a direction, and cannot all be 0";

fn size(text: &str) -> Result<[u32; 2], String> {
    let pair = text.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
    pair.ok_or_else(|| "use WIDTHxHEIGHT, such as 1024x768".into())
}
