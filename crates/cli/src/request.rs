//! What one can ask for. The command line and the MCP server read these same fields, so that they cannot drift apart.
//! The comments are the help of both.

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

/// The view that shows four in one picture.
pub const FOUR: &str = "four";

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inspect {
    /// The file: .step, .stp or .stl
    pub file: PathBuf,
    /// What the numbers in an STL file mean: mm, cm, m or in. Only if you know. Lengths are in mm then, and otherwise in the file's own units
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
    /// List one group in full: parts, bodies, features, radii, file or metadata
    #[arg(long, value_name = "GROUP", value_parser = GROUPS)]
    pub expand: Option<String>,
    /// Entries of the list. The default is 20, and an assistant gets at most 100. A list of metadata can end earlier
    #[arg(long, value_name = "N", requires = "expand")]
    pub limit: Option<usize>,
    /// Start the list at this entry. The first is 1
    #[arg(long, value_name = "N", requires = "expand")]
    pub from: Option<usize>,
    /// With expand: only these fields of each entry, such as ids and name. That makes long lists short
    #[arg(long, value_name = "NAME,...", value_delimiter = ',', requires = "expand")]
    pub fields: Option<Vec<String>>,
    /// In kg/m³, to get the mass. Only one that somebody told you. Without it, only a density in the file counts
    #[arg(long, value_name = "KG/M3")]
    pub density: Option<f64>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// The STEP file, .step or .stp
    pub file: PathBuf,
    /// Only the faces of this body, such as b3
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub body: Option<String>,
    /// plane, cylinder, cone, sphere, torus or freeform
    #[arg(long = "type", value_name = "TYPE", value_parser = FACE_KINDS)]
    pub r#type: Option<String>,
    /// Only cylinders and spheres with this radius in mm. Halve a diameter first
    #[arg(long, value_name = "MM", value_parser = radius)]
    pub radius: Option<f64>,
    /// Only the faces next to this one, such as b3.f17, with the edges in between and how they meet there
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub next_to: Option<String>,
    /// With next_to: only at edges that are convex, concave, tangent or unknown
    #[arg(long, value_name = "KIND", value_parser = Bend::NAMES, requires = "next_to")]
    pub edge: Option<String>,
    /// Instead of faces: hole, fillet, chamfer, pocket or unknown, by rules of geometry. Equal ones are one entry
    #[arg(long, value_name = "NAME", value_parser = FEATURES, conflicts_with_all = ["type", "radius", "next_to"])]
    pub feature: Option<String>,
    /// Entries of the list. The default is 20, and an assistant gets at most 100
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Start the list at this entry. The first is 1
    #[arg(long, value_name = "N")]
    pub from: Option<usize>,
    /// Only these fields of each entry, such as id and radius. That makes long lists short
    #[arg(long, value_name = "NAME,...", value_delimiter = ',')]
    pub fields: Option<Vec<String>>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// The file: .step, .stp or .stl
    pub file: PathBuf,
    /// A body b3, a face b3.f17, an edge b3.e5, a point of an edge (b3.e5.start, .end, .middle or .center), or any point in mm, such as 10,20,30
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub item: String,
    /// A second item, to measure the distance and the angle to it
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub to: Option<String>,
    /// For an STL file: mm, cm, m or in, as in inspect
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// The file: .step, .stp or .stl
    pub file: PathBuf,
    /// A direction x, y, z, and the plane's distance from the origin along it in mm, as in render: 0,0,1,25 is the plane z = 25
    #[arg(value_name = "NX,NY,NZ,OFFSET", value_parser = plane, allow_hyphen_values = true)]
    pub plane: [f64; 4],
    /// Only this body, such as b3
    #[arg(long, value_name = "ID", value_parser = checked::<Id>)]
    pub body: Option<String>,
    /// For an STL file: mm, cm, m or in, as in inspect
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
    /// Entries of the list. The default is 20, and an assistant gets at most 100
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Start the list at this entry. The first is 1
    #[arg(long, value_name = "N")]
    pub from: Option<usize>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diff {
    /// The file as it was
    pub old: PathBuf,
    /// The file as it is now. Both are STEP files, or both are STL files
    pub new: PathBuf,
    /// For two STL files: mm, cm, m or in, as in inspect
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
    /// Entries of the list. The default is 20, and an assistant gets at most 100
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Start the list at this entry. The first is 1
    #[arg(long, value_name = "N")]
    pub from: Option<usize>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The file: .step, .stp or .stl
    pub file: PathBuf,
    /// A body, face, edge or point, as in measure. Without it, the whole file
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub item: Option<String>,
    /// A second item, to check the distance or the angle to it
    #[arg(allow_hyphen_values = true, value_parser = checked::<Item>)]
    pub to: Option<String>,
    /// What to check, by its name in measure and inspect: diameter, radius, distance, axis_distance, angle_degrees, length, area, x_size, volume, mass_kg or bodies
    #[arg(long, value_name = "NAME")]
    pub value: String,
    /// The smallest value allowed. Lengths are in mm
    #[arg(long, value_name = "N", allow_hyphen_values = true)]
    pub min: Option<f64>,
    /// The largest value allowed
    #[arg(long, value_name = "N", allow_hyphen_values = true)]
    pub max: Option<f64>,
    /// For an STL file: mm, cm, m or in, as in inspect
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
    /// In kg/m³, to check mass_kg, as in inspect
    #[arg(long, value_name = "KG/M3")]
    pub density: Option<f64>,
}

#[derive(Args, Debug, Deserialize, JsonSchema)]
#[group(skip)] // it is part of a command with the same name
#[serde(deny_unknown_fields)]
pub struct Render {
    /// The file: .step, .stp or .stl
    pub file: PathBuf,
    /// For an STL file: mm, cm, m or in, as in inspect
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    pub units: Option<String>,
    /// iso, front, back, left, right, top or bottom, or four for iso, front, top and right in one picture. The default is iso
    #[arg(long, value_name = "NAME", value_parser = VIEWS.iter().map(|v| v.0).chain([FOUR]).collect::<Vec<_>>())]
    pub view: Option<String>,
    /// Look from azimuth and elevation in degrees, instead of a view: 0,0 is the front and 90,0 the right side. To repeat a picture, pass all six numbers of the camera in its reply
    #[arg(long, value_name = "AZ,EL", value_parser = camera, allow_hyphen_values = true, conflicts_with = "view")]
    pub camera: Option<Numbers>,
    /// Fill the picture with these bodies, faces or edges, such as b3, b3.f17 or b3.f1-f6
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub fit: Vec<String>,
    /// Enlarge the middle of the picture: 2 is twice as large
    #[arg(long, value_name = "N")]
    pub zoom: Option<f64>,
    /// Width and height in pixels. The default is 512 by 512, and an assistant gets at most 2048. A small picture costs fewer tokens
    #[arg(long, value_name = "WxH", value_parser = size)]
    pub size: Option<[u32; 2]>,
    /// solid, or transparent to see what is inside. The default is solid
    #[arg(long, value_name = "NAME", value_parser = ["solid", "transparent"])]
    pub style: Option<String>,
    /// Leave these bodies out, to see what is behind them, such as b3 or b1-b4
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub hide: Vec<String>,
    /// Draw only these bodies
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub isolate: Vec<String>,
    /// Draw these bodies, faces or edges in orange, also several as in b3.f1-f6
    #[arg(long, value_name = "ID,...", value_delimiter = ',', value_parser = checked_range)]
    #[serde(default)]
    pub highlight: Vec<String>,
    /// Write IDs on the picture: bodies or faces. The default is none
    #[arg(long, value_name = "WHAT", value_parser = Labels::NAMES)]
    pub labels: Option<String>,
    /// Draw the box around the model, with its three sizes
    #[arg(long)]
    #[serde(default)]
    pub envelope: bool,
    /// Cut the model open with a plane, to see inside: a direction x, y, z, and the plane's distance from the origin along it in mm. The side that the direction points to is removed: 0,0,1,25 removes everything above z = 25. Look from that side
    #[arg(long, value_name = "NX,NY,NZ,OFFSET", value_parser = plane, allow_hyphen_values = true)]
    pub section: Option<[f64; 4]>,
    /// Find and draw the sharp edges of an STL file
    #[arg(long)]
    #[serde(default)]
    pub stl_edges: bool,
    /// The color behind the model, such as FFFFFF. The default is E9EBED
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
