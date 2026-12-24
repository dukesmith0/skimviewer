"""Builds the SkimViewer generated test models. Every dimension is set here, so every answer is exact.

    pip install cadquery==2.8.0
    python generate.py [output_folder]
"""
import json, math, sys
from pathlib import Path

import cadquery as cq
from OCP.BRepBuilderAPI import BRepBuilderAPI_NurbsConvert, BRepBuilderAPI_Transform
from OCP.gp import gp_Ax1, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.Quantity import Quantity_Color, Quantity_TOC_sRGB
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_AsIs
from OCP.TCollection import TCollection_ExtendedString
from OCP.TDataStd import TDataStd_Name
from OCP.TDocStd import TDocStd_Document
from OCP.TopLoc import TopLoc_Location
from OCP.XCAFDoc import XCAFDoc_ColorSurf, XCAFDoc_DocumentTool

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "generated")
OUT.mkdir(parents=True, exist_ok=True)
PI = math.pi
expected = {}


class Doc:
    """A STEP document with names, colors and shared instances."""

    def __init__(self):
        self.doc = TDocStd_Document(TCollection_ExtendedString("XmlXCAF"))
        self.shapes = XCAFDoc_DocumentTool.ShapeTool_s(self.doc.Main())
        self.colors = XCAFDoc_DocumentTool.ColorTool_s(self.doc.Main())

    def part(self, wp, name, rgb=(0.7, 0.7, 0.72)):
        shape = wp.val().wrapped if hasattr(wp, "val") else wp
        # Bake any placement into the geometry. Otherwise the file gains an extra unnamed level.
        placement = shape.Location().Transformation()
        shape = BRepBuilderAPI_Transform(shape.Located(TopLoc_Location()), placement, True).Shape()
        label = self.shapes.AddShape(shape, False)
        TDataStd_Name.Set_s(label, TCollection_ExtendedString(name))
        self.colors.SetColor(label, Quantity_Color(*rgb, Quantity_TOC_sRGB), XCAFDoc_ColorSurf)
        return label

    def assembly(self, name):
        label = self.shapes.NewShape()
        TDataStd_Name.Set_s(label, TCollection_ExtendedString(name))
        return label

    def place(self, asm, part, x=0, y=0, z=0, rot_z=0, name=None):
        rot, move = gp_Trsf(), gp_Trsf()
        if rot_z:
            rot.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), math.radians(rot_z))
        move.SetTranslation(gp_Vec(x, y, z))
        label = self.shapes.AddComponent(asm, part, TopLoc_Location(move.Multiplied(rot)))
        if name:
            TDataStd_Name.Set_s(label, TCollection_ExtendedString(name))

    def save(self, file, unit="MM"):
        self.shapes.UpdateAssemblies()
        writer = STEPCAFControl_Writer()
        writer.SetNameMode(True)
        writer.SetColorMode(True)
        Interface_Static.SetCVal_s("write.step.unit", unit)
        Interface_Static.SetCVal_s("write.step.schema", "AP214IS")
        assert writer.Transfer(self.doc, STEPControl_AsIs)
        assert writer.Write(str(OUT / file)) == IFSelect_RetDone


def single(file, wp, name, unit="MM", **facts):
    d = Doc()
    d.part(wp, name)
    d.save(file, unit)
    expected[file] = {"bodies": 1, "unique_bodies": 1, **facts}


# --- Known shapes -----------------------------------------------------------------------------
single("block.step", cq.Workplane().box(10, 20, 30), "block",
       faces=6, volume_mm3=6000, envelope_mm=[10, 20, 30])
single("cylinder.step", cq.Workplane().circle(5).extrude(20), "cylinder",
       faces=3, volume_mm3=PI * 25 * 20, envelope_mm=[10, 10, 20],
       radius_mm=5, diameter_mm=10, circle_edge_length_mm=10 * PI, side_area_mm2=200 * PI)
single("cone.step", cq.Workplane(obj=cq.Solid.makeCone(10, 4, 15)), "cone",
       faces=3, volume_mm3=PI * 15 / 3 * (100 + 40 + 16), envelope_mm=[20, 20, 15],
       half_angle_deg=math.degrees(math.atan2(6, 15)))
single("sphere.step", cq.Workplane().sphere(12), "sphere",
       faces=1, volume_mm3=4 / 3 * PI * 12**3, envelope_mm=[24, 24, 24], radius_mm=12)
single("torus.step", cq.Workplane(obj=cq.Solid.makeTorus(20, 5)), "torus",
       faces=1, volume_mm3=2 * PI**2 * 20 * 25, envelope_mm=[50, 50, 10],
       major_radius_mm=20, minor_radius_mm=5)

# Two plates that do not overlap in X. Their planes are 4 mm apart, but the nearest points on the
# real, trimmed faces are 3 mm across and 4 mm up: 5 mm.
d = Doc()
d.part(cq.Workplane().box(10, 10, 1, centered=False), "lower plate")
d.part(cq.Workplane().box(10, 10, 1, centered=False).translate((13, 0, 5)), "upper plate", (0.8, 0.5, 0.2))
d.save("trimmed_distance.step")
expected["trimmed_distance.step"] = {
    "bodies": 2, "unique_bodies": 2, "faces": 12, "volume_mm3": 200, "envelope_mm": [23, 10, 6],
    "lower_top_face_z_mm": 1, "upper_bottom_face_z_mm": 5,
    "plane_distance_mm": 4, "face_minimum_distance_mm": 5}

# --- Stress -----------------------------------------------------------------------------------
single("plate_5000_holes.step",
       cq.Workplane().rect(505, 255).rarray(5, 5, 100, 50).circle(1.5).extrude(6), "plate 5000 holes",
       faces=5006, volume_mm3=505 * 255 * 6 - 5000 * PI * 1.5**2 * 6, envelope_mm=[505, 255, 6],
       hole_diameter_mm=3, hole_count=5000)

screw = (cq.Workplane().circle(5).extrude(6).faces("<Z").workplane().circle(3).extrude(20)
         .faces(">Z").workplane().polygon(6, 5 / math.cos(PI / 6)).cutBlind(-3))
hexagon = 6 * (2.5**2) * math.tan(PI / 6)  # 5 mm across flats
d = Doc()
part, asm = d.part(screw, "screw M6x20", (0.55, 0.57, 0.6)), d.assembly("10000 screws")
for i in range(10000):
    d.place(asm, part, (i % 100) * 12, (i // 100) * 12, name=f"screw {i + 1}")
d.save("screws_10000.step")
expected["screws_10000.step"] = {
    "bodies": 10000, "unique_bodies": 1,
    "volume_mm3": 10000 * (PI * 25 * 6 + PI * 9 * 20 - hexagon * 3),
    "envelope_mm": [99 * 12 + 10, 99 * 12 + 10, 26]}

d, volume = Doc(), 0
asm = d.assembly("1000 different bodies")
for i in range(1000):
    size = 5 + i * 0.01
    p = d.part(cq.Workplane().box(size, size, size).faces(">Z").workplane().hole(2),
               f"part {i + 1}", (0.3 + 0.6 * (i % 10) / 9, 0.5, 0.9 - 0.6 * (i % 10) / 9))
    d.place(asm, p, (i % 40) * 20, (i // 40) * 20)
    volume += size**3 - PI * size
d.save("bodies_1000_unique.step")
expected["bodies_1000_unique.step"] = {"bodies": 1000, "unique_bodies": 1000, "faces": 7000, "volume_mm3": volume}

# --- Section, recognition, units, precision -----------------------------------------------------
def hollow(outer, inner):
    return cq.Workplane().box(outer, outer, outer).cut(cq.Workplane().box(inner, inner, inner))

d = Doc()
d.part(hollow(60, 50), "outer shell", (0.3, 0.5, 0.8))
d.part(hollow(40, 30), "middle shell", (0.8, 0.5, 0.2))
d.part(cq.Workplane().box(20, 20, 20), "core", (0.3, 0.7, 0.4))
d.save("nested_boxes.step")
expected["nested_boxes.step"] = {
    "bodies": 3, "unique_bodies": 3, "faces": 30, "envelope_mm": [60, 60, 60],
    "volume_mm3": 60**3 - 50**3 + 40**3 - 30**3 + 20**3,
    "section_through_centre_filled_area_mm2": {"outer shell": 1100, "middle shell": 700, "core": 400}}

spline = BRepBuilderAPI_NurbsConvert(cq.Workplane().circle(5).extrude(20).val().wrapped, True).Shape()
single("spline_cylinder.step", spline, "cylinder stored as splines",
       faces=3, volume_mm3=PI * 25 * 20, envelope_mm=[10, 10, 20], recognized_radius_mm=5, analytic_faces=0)

single("inch_block.step",
       cq.Workplane().box(25.4, 50.8, 76.2).faces(">Z").workplane().hole(12.7), "inch block", unit="INCH",
       faces=7, native_unit="inch", envelope_mm=[25.4, 50.8, 76.2], envelope_in=[1, 2, 3],
       hole_diameter_in=0.5, volume_mm3=25.4**3 * (6 - PI * 0.25**2 * 3))

single("far_from_origin.step",
       cq.Workplane().circle(5).extrude(10).translate((1_000_000, 0, 0)), "1 km from origin",
       faces=3, volume_mm3=PI * 250, envelope_mm=[10, 10, 10], centre_x_mm=1_000_000, radius_mm=5)
single("tiny.step", cq.Workplane().box(0.1, 0.1, 0.1).faces(">Z").workplane().hole(0.04), "0.1 mm cube",
       faces=7, volume_mm3=0.001 - PI * 0.02**2 * 0.1, envelope_mm=[0.1, 0.1, 0.1], hole_diameter_mm=0.04)

# --- Features: one of each kind, all of them reaching the top at z = 20 -----------------------------
tip = 3 / math.tan(math.radians(59))  # of a 118 degree drill
at = lambda x, y, z=20: cq.Workplane("XY", origin=(x, y, z))
plate = (cq.Workplane().box(100, 60, 20, centered=(True, True, False))
         .edges("|Z and >X and >Y").fillet(5).edges("|Z and <X and >Y").chamfer(3)
         .cut(at(-35, -15).circle(4).extrude(-20))
         .cut(at(-15, -15).circle(3).extrude(-10))
         .cut(cq.Workplane(obj=cq.Solid.makeCone(3, 0, tip, cq.Vector(-15, -15, 10), cq.Vector(0, 0, -1))))
         .cut(at(10, -15).circle(3).extrude(-20)).cut(at(10, -15).circle(6).extrude(-5))
         .cut(at(-38, 10).circle(2.5).extrude(-20))
         .cut(cq.Workplane(obj=cq.Solid.makeCone(5, 2.5, 2.5, cq.Vector(-38, 10, 20), cq.Vector(0, 0, -1))))
         .cut(at(25, 12).rect(20, 12).extrude(-6))
         .union(at(-20, 15).circle(5).extrude(8))
         .cut(at(35, -15, 22).sphere(6)))
single("features.step", plate, "plate with features",
       faces=26, envelope_mm=[100, 60, 28],
       volume_mm3=100 * 60 * 20 - 25 * (1 - PI / 4) * 20 - 4.5 * 20 - PI * 16 * 20 - PI * 9 * (10 + tip / 3)
       - PI * (9 * 20 + 27 * 5) - PI * (6.25 * 20 + 2.5 * (25 + 12.5 + 6.25) / 3 - 6.25 * 2.5) - 20 * 12 * 6
       + PI * 25 * 8 - PI * 16 * 14 / 3,
       features={"through hole": {"diameter_mm": 8, "depth_mm": 20, "at_mm": [-35, -15]},
                 "blind hole": {"diameter_mm": 6, "depth_mm": 10, "at_mm": [-15, -15]},
                 "counterbored hole": {"diameter_mm": 6, "counterbore_mm": [12, 5], "depth_mm": 20, "at_mm": [10, -15]},
                 "countersunk hole": {"diameter_mm": 5, "countersink_mm": [10, 90], "depth_mm": 20, "at_mm": [-38, 10]},
                 "pocket": {"size_mm": [20, 12], "depth_mm": 6, "at_mm": [25, 12]},
                 "boss": {"diameter_mm": 10, "height_mm": 8, "at_mm": [-20, 15]},
                 "fillet": {"radius_mm": 5, "at_mm": [45, 25]},
                 "chamfer": {"width_mm": 3 * math.sqrt(2), "at_mm": [-48.5, 28.5]},
                 "unknown": {"type": "sphere", "radius_mm": 6, "at_mm": [35, -15]}})

# --- Tree, names, colors, nested and rotated instances ----------------------------------------
d = Doc()
bracket = d.part(cq.Workplane().box(30, 10, 5), "bracket", (0.9, 0.1, 0.1))
pin = d.part(cq.Workplane().circle(2).extrude(15), "pin", (0.1, 0.2, 0.9))
sub, top = d.assembly("bracket with pins"), d.assembly("top assembly")
d.place(sub, bracket, name="bracket 1")
d.place(sub, pin, x=-10, z=2.5, name="pin left")
d.place(sub, pin, x=10, z=2.5, name="pin right")
d.place(top, sub, name="straight")
d.place(top, sub, x=60, rot_z=90, name="rotated 90")
d.save("nested_assembly_colors.step")
expected["nested_assembly_colors.step"] = {
    "bodies": 6, "unique_bodies": 2, "volume_mm3": 2 * (1500 + 2 * PI * 4 * 15),
    "tree": {"top assembly": {"straight": ["bracket 1", "pin left", "pin right"],
                              "rotated 90": ["bracket 1", "pin left", "pin right"]}},
    "envelope_mm": [80, 30, 20],
    "colors_srgb": {"bracket": [0.9, 0.1, 0.1], "pin": [0.1, 0.2, 0.9]}}

(OUT / "expected.json").write_text(json.dumps(expected, indent=2) + "\n")
print(f"wrote {len(expected)} models to {OUT}")
