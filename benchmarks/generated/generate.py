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
soft = (at(2, 14).rect(16, 12).extrude(-8).edges("|Z").fillet(3).faces("<Z").edges().fillet(1))  # a pocket without sharp corners
def make_plate(hole=4, deep=6, dimple=True):
    plate = (cq.Workplane().box(100, 60, 20, centered=(True, True, False))
             .edges("|Z and >X and >Y").fillet(5).edges("|Z and <X and >Y").chamfer(3)
             .cut(at(-15, -15).circle(3).extrude(-10))
             .cut(cq.Workplane(obj=cq.Solid.makeCone(3, 0, tip, cq.Vector(-15, -15, 10), cq.Vector(0, 0, -1))))
             .cut(at(10, -15).circle(3).extrude(-20)).cut(at(10, -15).circle(6).extrude(-5))
             .cut(at(-38, 10).circle(2.5).extrude(-20))
             .cut(cq.Workplane(obj=cq.Solid.makeCone(5, 2.5, 2.5, cq.Vector(-38, 10, 20), cq.Vector(0, 0, -1))))
             .cut(at(25, 12).rect(20, 12).extrude(-deep)).cut(soft)
             .union(at(-20, 15).circle(5).extrude(8)))
    if dimple:
        plate = plate.cut(at(35, -15, 22).sphere(6))
    for side in (-1, 1):  # many programs store a hole as two halves
        half = at(-35, -15).circle(hole).extrude(-20).intersect(cq.Workplane().box(20, 20, 60).translate((-35 + 10 * side, -15, 10)))
        plate = plate.cut(half, clean=False)
    return plate

soft_area, soft_around = 16 * 12 - (4 - PI) * 9, 32 + 6 * PI
soft_volume = 8 * soft_area - soft_around * (1 - PI / 4) + PI * (5 / 3 - PI / 2)  # less the fillet at its floor
single("features.step", make_plate(), "plate with features",
       faces=42, envelope_mm=[100, 60, 28],  # 19 planes, 16 cylinders, 2 cones, 4 tori, 1 sphere
       volume_mm3=100 * 60 * 20 - 25 * (1 - PI / 4) * 20 - 4.5 * 20 - PI * 16 * 20 - PI * 9 * (10 + tip / 3)
       - PI * (9 * 20 + 27 * 5) - PI * (6.25 * 20 + 2.5 * (25 + 12.5 + 6.25) / 3 - 6.25 * 2.5) - 20 * 12 * 6
       - soft_volume + PI * 25 * 8 - PI * 16 * 14 / 3,
       features=[  # the fields as the CLI gives them, in mm and degrees
           {"feature": "through hole", "count": 1, "diameter": 8, "depth": 20, "at": [-35, -15, 20]},
           {"feature": "blind hole", "count": 1, "diameter": 6, "depth": 10, "tip_angle_degrees": 118, "at": [-15, -15, 20]},
           {"feature": "through hole", "count": 1, "diameter": 6, "depth": 20, "counterbore_diameter": 12, "counterbore_depth": 5, "at": [10, -15, 20]},
           {"feature": "through hole", "count": 1, "diameter": 5, "depth": 20, "countersink_diameter": 10, "countersink_angle_degrees": 90, "at": [-38, 10, 20]},
           {"feature": "pocket", "count": 1, "length": 20, "width": 12, "depth": 6, "at": [25, 12, 14]},
           {"feature": "pocket", "count": 1, "length": 16, "width": 12, "depth": 8, "at": [2, 14, 12]},
           {"feature": "chamfer", "count": 1, "leg": 3, "angle_degrees": 45},
           {"feature": "fillet", "count": 1, "radius": 5},
           {"feature": "fillet", "count": 4, "radius": 3},
           {"feature": "fillet", "count": 8, "radius": 1}])

# The same plate after somebody has worked on it, for the comparison of two versions
single("features_v2.step", make_plate(hole=4.5, deep=7, dimple=False), "plate with features",
       faces=41, envelope_mm=[100, 60, 28],
       volume_mm3=expected["features.step"]["volume_mm3"] - PI * (4.5**2 - 16) * 20 - 20 * 12 + PI * 16 * 14 / 3,
       changes_from="features.step", changed_features=[["through hole", {"diameter": 8, "depth": 20}, {"diameter": 9, "depth": 20}],
                                                      ["pocket", {"length": 20, "width": 12, "depth": 6}, {"length": 20, "width": 12, "depth": 7}]])

# Pairs in which every face has the same area and the same ends of its edges
cap = PI * 16 * 14 / 3  # 4 mm of a ball of 6 mm
flat = lambda: cq.Workplane().box(40, 30, 10, centered=(True, True, False))
single("dimple.step", flat().cut(at(0, 0, 12).sphere(6)), "plate", faces=7, envelope_mm=[40, 30, 10], volume_mm3=12000 - cap)
single("dome.step", flat().union(at(0, 0, 8).sphere(6)), "plate", faces=7, envelope_mm=[40, 30, 14], volume_mm3=12000 + cap)
for name, turn in (("twist_left", -90), ("twist_right", 90)):
    single(f"{name}.step", cq.Workplane().polygon(4, 20 * math.sqrt(2)).twistExtrude(40, turn), "column", faces=6,
           envelope_mm=[20 * math.sqrt(2)] * 2 + [40], volume_mm3=20 * 20 * 40)

# As many programs write it: a drilled hole in two halves, also its tip, and a pocket whose corners are pieces of a ball
halves = (cq.Workplane().box(40, 40, 20, centered=(True, True, False))
          .cut(at(6, 0).rect(20, 10).extrude(-6).edges("|Z or <Z").fillet(2)))
drill = at(-12, 0).circle(3).extrude(-10).union(cq.Workplane(obj=cq.Solid.makeCone(3, 0, tip, cq.Vector(-12, 0, 10), cq.Vector(0, 0, -1))))
for side in (-1, 1):
    halves = halves.cut(drill.intersect(cq.Workplane().box(20, 20, 60).translate((-12 + 10 * side, 0, 10))), clean=False)
single("halves.step", halves, "block in halves",
       faces=6 + 4 + 17, envelope_mm=[40, 40, 20],  # the pocket: floor, 4 walls, 4 + 4 fillets, 4 corners
       volume_mm3=40 * 40 * 20 - PI * 9 * (10 + tip / 3) - 4 * (200 - (4 - PI) * 4) - (2 * 96 + 44 * PI + 16 * PI / 3),
       features=[{"feature": "blind hole", "count": 1, "diameter": 6, "depth": 10, "tip_angle_degrees": 118, "at": [-12, 0, 20]},
                 {"feature": "pocket", "count": 1, "length": 20, "width": 10, "depth": 6, "at": [6, 0, 14]},
                 {"feature": "fillet", "count": 12, "radius": 2}])

# What only looks like a hole or has more than one height: two round grooves, one with rounded corners, a blind hole with seven
# pins around its middle, a pocket with two islands, a pocket that is
# cut into a step, and a stepped hole with rounded edges in a part that is round and rounded too
disc = lambda x, y, z, r, height: at(x, y, z).circle(r).extrude(height)
soft_groove = disc(-20, 12, 15, 11, 5).cut(disc(-20, 12, 15, 5, 5)).faces("<Z").edges().fillet(1)
grooves = (cq.Workplane().box(120, 60, 20, centered=(True, True, False)).union(at(50, 0).rect(20, 60).extrude(4))
           .cut(disc(-45, 12, 17, 10, 3).cut(disc(-45, 12, 17, 7, 3))).cut(soft_groove)
           .cut(disc(-45, -15, 15, 8, 5).cut(at(-45, -15, 15).polarArray(5.5, 0, 360, 7).circle(1.5).extrude(3)))
           .cut(at(-10, -15, 14).rect(30, 20).extrude(6)).union(at(-15, -15, 14).rect(4, 4).extrude(2)).union(at(-2, -15, 14).rect(5, 5).extrude(6))
           .cut(at(40, 0, 12).rect(20, 16).extrude(12)))
arc = lambda r, z, x, y: (r + x * 0.5**0.5, z + y * 0.5**0.5)  # the middle of a quarter circle
stepped = (cq.Workplane("XZ").moveTo(3.25, -6).lineTo(7.25, -6).threePointArc(arc(7.25, -5.25, 0.75, -0.75), (8, -5.25)).lineTo(8, 20).lineTo(5, 20)
           .lineTo(5, 9).threePointArc(arc(4, 9, 1, -1), (4, 8)).lineTo(3.25, 8).threePointArc(arc(3.25, 7.25, -0.75, 0.75), (2.5, 7.25))
           .lineTo(2.5, -5.25).threePointArc(arc(3.25, -5.25, -0.75, -0.75), (3.25, -6)).close().revolve(360, (0, 0, 0), (0, 1, 0)))
grooves = grooves.cut(disc(15, 15, 0, 8, 20)).union(stepped.translate((15, 15, 0)))
round_off = lambda r, away, inner: 2 * PI * (away * (1 - PI / 4) * r**2 + inner * (5 / 6 - PI / 4) * r**3)
single("grooves.step", grooves, "plate with grooves and islands",
       faces=9 + 4 + 6 + (2 + 7 * 2) + 15 + 5 + 9, envelope_mm=[120, 60, 30],
       volume_mm3=120 * 60 * 20 + 20 * 60 * 4 - PI * 51 * 3 - PI * (96 * 5 - 32 * (1 - PI / 4)) - PI * (64 * 5 - 7 * 1.5**2 * 3)
       - (30 * 20 * 6 - 16 * 2 - 25 * 6) - 16 * (20 * 8 + 10 * 4)
       + PI * (64 * 6 - 25 * 12 - 6.25 * 14) + round_off(1, 5, -1) - round_off(0.75, 2.5 + 2.5, 2) - round_off(0.75, 8, -1),
       features=[{"feature": "blind hole", "count": 1, "diameter": 16, "depth": 5, "at": [-45, -15, 20]},
                 {"feature": "pocket", "count": 1, "length": 30, "width": 20, "depth": 6, "at": [-10, -15, 14]},
                 {"feature": "pocket", "count": 1, "length": 20, "width": 16, "at": [40, 0, 12]},
                 # Not right, but how it is: behind a rounded edge, the two steps are not seen as one hole.
                 {"feature": "blind hole", "count": 1, "diameter": 10, "at": [15, 15, 20]},
                 {"feature": "through hole", "count": 1, "diameter": 5, "at": [15, 15, 7.25]},
                 {"feature": "fillet", "count": 3, "radius": 1}, {"feature": "fillet", "count": 3, "radius": 0.75}])

# Four blind holes with something low on their floor or a groove in it, and three round grooves around a boss: with a step, with a
# long chamfer, and of half the depth
ring = lambda x, y, z, r, inner, height: disc(x, y, z, r, height).cut(disc(x, y, z, inner, height))
floors = (cq.Workplane().box(150, 90, 40, centered=(True, True, False))
          .cut(disc(-55, 22, 10, 10, 30).cut(disc(-55, 22, 10, 2, 0.5)))
          .cut(disc(-18, 22, 28, 15, 12)).cut(ring(-18, 22, 27.7, 15, 13, 0.3))
          .cut(disc(20, 22, 10, 10, 30).cut(ring(20, 22, 10, 8, 6, 0.5)))
          .cut(disc(55, 22, 10, 10, 30)).cut(ring(55, 22, 8, 10, 7, 2))
          .cut(disc(-55, -22, 30, 10, 10).cut(disc(-55, -22, 30, 8, 4)).cut(disc(-55, -22, 34, 5, 6)))
          .cut(disc(-18, -22, 30, 10, 10).cut(disc(-18, -22, 30, 7, 4)).cut(at(-18, -22, 34).circle(7).workplane(offset=6).circle(3).loft()))
          .cut(disc(20, -22, 30, 10, 10).cut(disc(20, -22, 30, 7, 5))))
single("floors.step", floors, "block with floors",
       faces=6 + 4 + 4 + 6 + 4 + 6 + 5 + 4, envelope_mm=[150, 90, 40],
       volume_mm3=150 * 90 * 40 - PI * (100 * 30 - 4 * 0.5) - PI * (225 * 12 + 56 * 0.3) - PI * (100 * 30 - 28 * 0.5) - PI * (100 * 30 + 51 * 2)
       - PI * (100 * 10 - 64 * 4 - 25 * 6) - PI * (100 * 10 - 49 * 4 - 79 * 2) - PI * (100 * 10 - 49 * 5),
       features=[{"feature": "blind hole", "count": 2, "diameter": 20, "depth": 30}, {"feature": "blind hole", "count": 1, "diameter": 30, "depth": 12.3, "at": [-18, 22, 40]},
                 {"feature": "blind hole", "count": 1, "diameter": 20, "depth": 32, "at": [55, 22, 40]},
                 # The inside of the low ring is one of its own.
                 {"feature": "blind hole", "count": 1, "diameter": 12, "depth": 0.5, "at": [20, 22, 10.5]}])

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
# With one more pin
d.place(top, pin, y=-30, name="pin on its own")
d.save("nested_assembly_colors_v2.step")
expected["nested_assembly_colors_v2.step"] = {
    "bodies": 7, "unique_bodies": 2, "volume_mm3": 2 * 1500 + 5 * PI * 4 * 15, "envelope_mm": [80, 47, 20],
    "changes_from": "nested_assembly_colors.step", "added": ["pin on its own"]}
expected["nested_assembly_colors.step"] = {
    "bodies": 6, "unique_bodies": 2, "volume_mm3": 2 * (1500 + 2 * PI * 4 * 15),
    "tree": {"top assembly": {"straight": ["bracket 1", "pin left", "pin right"],
                              "rotated 90": ["bracket 1", "pin left", "pin right"]}},
    "envelope_mm": [80, 30, 20],
    "colors_srgb": {"bracket": [0.9, 0.1, 0.1], "pin": [0.1, 0.2, 0.9]}}

(OUT / "expected.json").write_text(json.dumps(expected, indent=2) + "\n")
print(f"wrote {len(expected)} models to {OUT}")
