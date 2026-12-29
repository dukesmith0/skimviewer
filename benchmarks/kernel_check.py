"""Checks the kernel against the generated models' known answers, and against bad input.

    python benchmarks/kernel_check.py [path/to/skimview-kernel.exe]
"""
import json, math, os, re, shutil, struct, subprocess, sys, tempfile, unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "benchmarks/generated"
KERNEL = ROOT / "target/kernel/skimview-kernel.exe"
LARGE = {"plate_5000_holes.step", "screws_10000.step", "bodies_1000_unique.step"}


TRIANGLES = """ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }'));
ENDSEC;
DATA;
#2=APPLICATION_CONTEXT('managed model based 3d engineering');
#3=SHAPE_DEFINITION_REPRESENTATION(#4,#10);
#4=PRODUCT_DEFINITION_SHAPE('','',#5);
#5=PRODUCT_DEFINITION('design','',#6,#9);
#6=PRODUCT_DEFINITION_FORMATION('','',#7);
#7=PRODUCT('t','t','',(#8));
#8=PRODUCT_CONTEXT('',#2,'mechanical');
#9=PRODUCT_DEFINITION_CONTEXT('part definition',#2,'design');
#10=TESSELLATED_SHAPE_REPRESENTATION('',(#11),#20);
#11=TESSELLATED_SOLID('',(#100,#101,#102,#103),$);
#20=(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#24)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#21,#22,#23)) REPRESENTATION_CONTEXT('',''));
#21=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#22=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));
#23=(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT());
#24=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#21,'distance_accuracy_value','');
#90=COORDINATES_LIST('',4,POINTS);
FACES
ENDSEC;
END-ISO-10303-21;
"""


def bench(file, *args):
    return subprocess.run([KERNEL, "bench", file, *args], capture_output=True, timeout=60)


def size(envelope):
    return [high - low for low, high in zip(*envelope)]


class KnownAnswers(unittest.TestCase):
    def test_generated_models(self):
        answers = {n: a for n, a in json.loads((MODELS / "expected.json").read_text()).items() if n not in LARGE}
        with ThreadPoolExecutor(6) as pool:
            for options in (["--repair", "light"], ["--repair", "full"], ["--preview", "--threads", "1"]):
                runs = pool.map(lambda name: bench(MODELS / name, *options), answers)
                self.check(answers, options, runs)

    def check(self, answers, options, runs):
        for (name, want), run in zip(answers.items(), runs, strict=True):
            with self.subTest(name, options=options):
                self.assertEqual(run.returncode, 0, run.stderr)
                got = json.loads(run.stdout)
                self.assertEqual(got["failed_faces"], 0)
                self.assertGreater(got["triangles"], 0)
                for key in ("bodies", "unique_bodies", "faces"):
                    if key in want:
                        self.assertEqual(got[key], want[key], key)
                for g, w in zip(size(got["envelope"]), want["envelope_mm"], strict=True):
                    self.assertAlmostEqual(g, w, delta=1e-6)

    def test_mimalloc(self):
        for off, want in (("0", True), ("1", False)):  # where it cannot take over malloc, Windows' heap does the work
            environment = os.environ | {"MIMALLOC_VERBOSE": "1", "MIMALLOC_DISABLE_REDIRECT": off}
            run = subprocess.run([KERNEL, "bench", MODELS / "block.step"], capture_output=True, timeout=60, env=environment)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual(b"malloc is redirected" in run.stderr, want)

    def triangles(self, *options, change=lambda text: text):
        points = [(0, 0, 0), (10, 0, 0), (0, 20, 0), (0, 0, 30)]
        faces = [(1, 3, 2), (1, 2, 4), (1, 4, 3), (2, 3, 4)]
        lines = [f"#{100 + i}=TRIANGULATED_FACE('',#90,4,(),$,(),({t}));" for i, t in enumerate(faces)]
        text = TRIANGLES.replace("FACES", "\n".join(lines)).replace("POINTS", str(tuple(tuple(map(float, p)) for p in points)))
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        (folder / "triangles.step").write_text(change(text))
        run = bench(folder / "triangles.step", *options)
        self.assertEqual(run.returncode, 0, run.stderr)
        return json.loads(run.stdout)

    def test_solid_made_of_triangles_only(self):
        """AP242 files can hold ready-made triangles instead of exact surfaces."""
        for options in ([], ["--preview", "--threads", "1"]):
            with self.subTest(options=options):
                got = self.triangles(*options)
                self.assertEqual((got["bodies"], got["faces"], got["failed_faces"], got["triangles"]), (1, 4, 0, 4))
                self.assertEqual(size(got["envelope"]), [10, 20, 30])

    def test_unreadable_triangles_count_as_failed(self):
        def strip_to_nowhere(text):
            return text.replace("#103=TRIANGULATED_FACE('',#90,4,(),$,(),((2, 3, 4)));", "#103=COMPLEX_TRIANGULATED_FACE('',#90,4,(),$,(),((2,3,9)),());")

        got = self.triangles(change=strip_to_nowhere)
        self.assertEqual((got["bodies"], got["failed_faces"]), (1, 1))

        def normal_without_length(text):
            """The reader gives up on the whole second solid."""
            second = "#12=TESSELLATED_SOLID('',(#100,#110),$);\n#110=TRIANGULATED_FACE('',#90,4,((0.,0.,0.)),$,(),((2,3,4)));\n"
            return text.replace("(#11),#20", "(#11,#12),#20").replace("#20=", second + "#20=")

        got = self.triangles(change=normal_without_length)
        self.assertEqual(got["bodies"], 1)
        self.assertGreaterEqual(got["failed_faces"], 1)

    def changed_file(self, *changes, extra="", model="block.step"):
        """A model with some of its lines replaced."""
        text = (MODELS / model).read_text()
        for old, new in changes:
            self.assertEqual(text.count(old), 1, old)
            text = text.replace(old, new)
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        file = folder / "changed.step"
        file.write_text(text.replace("ENDSEC;\nEND-ISO", extra + "ENDSEC;\nEND-ISO"))
        return file

    def changed_block(self, *changes, **options):
        run = bench(self.changed_file(*changes, **options))
        self.assertEqual(run.returncode, 0, run.stderr)
        return json.loads(run.stdout)

    def test_a_face_that_cannot_be_read_counts_as_failed(self):
        got = self.changed_block(("#17 = ADVANCED_FACE('',(#18),#32,.F.);", "#17 = ADVANCED_FACE('',(#18),#9000,.F.);"),
                                 extra="#9000 = BOUNDED_SURFACE('');\n")
        self.assertEqual((got["faces"], got["failed_faces"]), (6, 1))

    def test_a_face_that_is_not_in_the_file_counts_as_failed(self):
        face, shell, solid = "#331 = ADVANCED_FACE('',(#332),#72,.F.);\n", "#16 = CLOSED_SHELL(", "#15 = MANIFOLD_SOLID_BREP('',#16);"
        turned = ("'',(#17,#137,#237,#284,#331,#338)", "'',(#17,#137,#237,#284,#9000,#338)")
        for name, changes, extra in (
            ("not there", [(face, "")], ""),
            ("of a type that nobody knows", [(face, face.replace("ADVANCED_FACE", "SOMETHING_NEW_FACE"))], ""),
            ("not there, and listed the other way round", [(face, ""), turned], "#9000 = ORIENTED_FACE('',*,#331,.F.);\n"),
            ("there, but listed the other way round, which OCCT cannot read", [turned], "#9000 = ORIENTED_FACE('',*,#331,.F.);\n"),
            ("not there, in an open shell", [(face, ""), (shell, "#16 = OPEN_SHELL("), (solid, "#15 = SHELL_BASED_SURFACE_MODEL('',(#16));")], ""),
        ):
            with self.subTest(name):
                got = self.changed_block(*changes, extra=extra)
                self.assertEqual((got["bodies"], got["faces"], got["failed_faces"]), (1, 6, 1))

        # One face of a hollow, and two of another body. The first two bodies have 12 faces, the core has 6.
        names = {body["name"]: i for i, body in enumerate(self.structure(MODELS / "nested_boxes.step")["bodies"])}
        file = self.changed_file(("#543 = ADVANCED_FACE('',(#544),#456,.T.);\n", ""), ("#1365,#1485,", "#9001,#9002,"), model="nested_boxes.step")
        lost = dict.fromkeys(names.values(), 0)
        for kind, data in self.records(file):
            if kind == 2:
                body, stage, *_, faces = struct.unpack_from("<5I", data)
                lost[body] = sum(struct.unpack_from("<I", data, 104 + 128 * i + 24)[0] & 1 for i in range(faces))
        self.assertEqual(sorted(lost.values()), [0, 1, 2], (names, lost))

    def records(self, file):
        run = subprocess.run([KERNEL, "load", file], capture_output=True, timeout=60)
        self.assertEqual(run.returncode, 0, run.stderr)
        at = 0
        while at < len(run.stdout):
            kind, length = struct.unpack_from("<II", run.stdout, at)
            yield kind, run.stdout[at + 8:at + 8 + length]
            at += 8 + length

    def structure(self, file):
        return next(json.loads(data) for kind, data in self.records(file) if kind == 1)

    def hidden(self, *changes, **options):
        """The names of the bodies in the tree that the file hides, and of those that it shows."""
        nodes = [node for node in self.structure(self.changed_file(*changes, **options))["nodes"] if node["body"] >= 0]
        return [n["name"] for n in nodes if n["hidden"]], [n["name"] for n in nodes if not n["hidden"]]

    def test_one_hidden_copy(self):
        """The file has two copies of a sub-assembly, "straight" and "rotated 90", each with one bracket and two pins."""
        def hide(placement, part, style, also=""):
            return self.hidden(model="nested_assembly_colors.step", extra=f"""#90001 = SHAPE_REPRESENTATION('',(#11),#23);
#90002 = SHAPE_DEFINITION_REPRESENTATION({placement},#90001);
#90003 = PRESENTATION_STYLE_BY_CONTEXT((#548),#90001);
#90004 = OVER_RIDING_STYLED_ITEM('',(#90003),{part},{style});
#90005 = INVISIBILITY(({also or "#90004"}));
""" + (f"{also} = PRESENTATION_LAYER_ASSIGNMENT('secret','',(#90004));\n" if also else ""))

        everything = ["bracket 1", "pin left", "pin right"]
        for layer in ("", "#90006"):
            with self.subTest(layer=layer):
                self.assertEqual(hide("#523", "#417", "#537", layer), (["pin left"] * 2, ["bracket 1", "pin right"] * 2))
                self.assertEqual(hide("#57", "#68", "#546", layer), (everything, everything))

    def test_one_hidden_repeat_of_a_shape(self):
        """Two parts that are placed as mapped items share one shape. The whole assembly can have a place of its own."""
        def hide(*items, listed="#9010,#9011"):
            return self.hidden(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9004 = PRODUCT_DEFINITION_SHAPE('','',#9003);
#9005 = SHAPE_DEFINITION_REPRESENTATION(#9004,#9006);
#9006 = SHAPE_REPRESENTATION('',(""" + listed + """),#345);
#9007 = REPRESENTATION_MAP(#11,#10);
#9010 = MAPPED_ITEM('',#9007,#11);
#9011 = MAPPED_ITEM('',#9007,#9021);
#9020 = AXIS2_PLACEMENT_3D('',#9022,#9024,#9025);
#9022 = CARTESIAN_POINT('',(0.,50.,0.));
#9021 = AXIS2_PLACEMENT_3D('',#9023,#9024,#9025);
#9023 = CARTESIAN_POINT('',(200.,0.,0.));
#9024 = DIRECTION('',(0.,0.,1.));
#9025 = DIRECTION('',(1.,0.,0.));
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','at 0','',#9003,#5,$);
#9031 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','at 200','',#9003,#5,$);
""" + "".join(f"#{9040 + i} = STYLED_ITEM('',(),{item});\n" for i, item in enumerate(items)) +
                               f"#9050 = INVISIBILITY(({','.join(f'#{9040 + i}' for i in range(len(items)))}));\n")

        for listed in ("#9010,#9011", "#9020,#9010,#9011"):
            with self.subTest(listed):
                self.assertEqual(hide("#9010", listed=listed), (["at 0"], ["at 200"]))
                self.assertEqual(hide("#9011", listed=listed), (["at 200"], ["at 0"]))
                self.assertEqual(hide("#9010", "#9011", listed=listed), (["at 0", "at 200"], []))
                self.assertEqual(hide("#15", listed=listed), (["at 0", "at 200"], []))  # the solid itself
                self.assertEqual(hide("#9006", listed=listed), (["at 0", "at 200"], []))  # the whole assembly
        self.assertEqual(hide("#9011", listed="#9020,#9011"), (["at 0"], []))  # only one is there, and the first use gets it

    def test_a_hidden_layer(self):
        style = re.search(r"#\d+(?= = STYLED_ITEM)", (MODELS / "block.step").read_text())[0]
        whole = "#9010 = STYLED_ITEM('',(),#10);\n"  # a style of the part's whole representation
        for name, hidden, shown, expected in (("the solid", "#15", "", True), ("its style", style, "", True), ("all", "#9010", "", True), ("one face", "#17", "", False),
                                              ("on two layers, and one shows", "#15", style, False)):
            with self.subTest(name):
                got = self.hidden(extra=f"""#9001 = PRESENTATION_LAYER_ASSIGNMENT('secret','',({hidden}));
#9002 = INVISIBILITY((#9001));
""" + (f"#9003 = PRESENTATION_LAYER_ASSIGNMENT('seen','',({shown}));\n" if shown else "") + whole)
                self.assertEqual(len(got[not expected]), 1, got)
        for name, extra in (("no list", "#9001 = INVISIBILITY($);\n"), ("a layer without one", "#9001 = INVISIBILITY((#9002));\n#9002 = PRESENTATION_LAYER_ASSIGNMENT('secret','',$);\n")):
            with self.subTest(name):
                self.assertEqual(self.hidden(extra=extra), ([], ["block"]))

    def test_a_part_placed_larger_or_mirrored(self):
        """The standard says: a point goes to origin + scale * axes * point. The block goes from (0, 0, 0) to (10, 20, 30) here."""
        def operator(at, scale, x, y, z, origin):
            lines = [f"#{at + i} = DIRECTION('',{tuple(map(float, v))});" for i, v in enumerate((x, y, z)) if v]
            a, b, c = (f"#{at + i}" if v else "$" for i, v in enumerate((x, y, z)))
            return "\n".join([*lines, f"#{at + 3} = CARTESIAN_POINT('',{tuple(map(float, origin))});",
                              f"#{at + 4} = CARTESIAN_TRANSFORMATION_OPERATOR_3D('','',$,{a},{b},#{at + 3},{float(scale)},{c});\n"])

        def go(points, scale, x, y, z, origin):
            return [[origin[i] + scale * sum(p[k] * axis[i] for k, axis in enumerate((x, y, z))) for i in range(3)] for p in points]

        def part(at):
            return f"""#{at} = PRODUCT('group','group','',(#8));
#{at + 1} = PRODUCT_DEFINITION_FORMATION('','',#{at});
#{at + 2} = PRODUCT_DEFINITION('design','',#{at + 1},#9);
#{at + 3} = PRODUCT_DEFINITION_SHAPE('','',#{at + 2});
#{at + 4} = SHAPE_DEFINITION_REPRESENTATION(#{at + 3},#{at + 5});
#{at + 5} = SHAPE_REPRESENTATION('',(#11),#345);
"""

        def place(at, parent, child, child_shape, by):
            return f"""#{at} = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#{parent + 2},#{child},$);
#{at + 1} = PRODUCT_DEFINITION_SHAPE('','',#{at});
#{at + 2} = CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{at + 3},#{at + 1});
#{at + 3} = ( REPRESENTATION_RELATIONSHIP('','',#{child_shape},#{parent + 5}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by}) SHAPE_REPRESENTATION_RELATIONSHIP() );
"""

        plain, turned = ((1, 0, 0), (0, 1, 0), (0, 0, 1)), ((0, 1, 0), (-1, 0, 0), (0, 0, 1))
        mirrored, across = ((1, 0, 0), (0, 1, 0), (0, 0, -1)), ((0, 1, 0), (1, 0, 0), (0, 0, 1))
        corners = [(x, y, z) for x in (-5, 5) for y in (-10, 10) for z in (-15, 15)]
        first = (2, *plain, (10, 20, 30))
        # Without an axis, the standard takes z = (0, 0, 1), x = (1, 0, 0) and y = (0, 1, 0), and x = (0, 1, 0) if z lies along x.
        X, Y, Z, down, back = (1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)
        left_out = [((x, y, z), meant) for x, y, z, *meant in (
            (None, None, None, X, Y, Z), (X, back, None, X, back, Z), (None, back, None, X, back, Z), (Y, X, None, Y, X, Z), (None, None, down, X, Y, down),
            (X, None, down, X, Y, down), (X, back, down, X, back, down), (None, Z, X, Y, Z, X), (None, down, X, Y, down, X),
            (X, None, (0, 1, 1), X, (0, .5 ** .5, -(.5 ** .5)), (0, .5 ** .5, .5 ** .5)),
            # It gives no y if that lies along another axis. The part is not mirrored then
            (Y, None, None, Y, (-1, 0, 0), Z), (Y, None, Z, Y, (-1, 0, 0), Z), (None, None, X, Y, Z, X), (Y, Z, None, Y, Z, X))]
        cases = [(s, s) for s in ((1, *plain, (0, 0, 0)), (2, *plain, (0, 0, 0)), (2, *plain, (1000, 100, 10)), (.5, *plain, (1000, 100, 10)), (.5, *turned, (1000, 100, 10)),
                       (1, *mirrored, (1000, 100, 10)), (2, *mirrored, (0, 0, 0)), (.5, *across, (1000, 100, 10)))]
        cases += [((scale, *written, (1000, 100, 10)), (scale, *meant, (1000, 100, 10))) for scale in (1, 2) for written, meant in left_out]
        for written, second in cases:
            both = operator(9500, *first) + operator(9600, *written)
            twice = part(9100) + part(9200) + place(9300, 9200, 5, 10, 9504) + place(9400, 9100, 9202, 9205, 9604)
            inside = part(9100).replace("(#11),#345", "(#11,#9700),#345") + """#9700 = MAPPED_ITEM('',#9701,#9604);
#9701 = REPRESENTATION_MAP(#11,#9702);
#9702 = SHAPE_REPRESENTATION('',(#11,#9703),#345);
#9703 = MAPPED_ITEM('',#9704,#9504);
#9704 = REPRESENTATION_MAP(#11,#10);
"""
            for name, extra in (("in two assemblies", twice), ("repeated inside a part", inside)):
                with self.subTest(name, written=written):
                    file = self.changed_file(extra=both + extra)
                    placed = [n["transform"] for n in self.structure(file)["nodes"] if n["body"] >= 0 and "transform" in n]
                    at = [[sum(m[4 * i + k] * (*c, 1)[k] for k in range(4)) for i in range(3)] for m in placed[-1:] for c in corners]
                    for got, want in zip(at, go(go(corners, *first), *second), strict=True):
                        for g, w in zip(got, want, strict=True):
                            self.assertAlmostEqual(g, w, delta=1e-9)

    def test_an_edge_without_a_curve_does_not_lose_the_rest(self):
        got = self.changed_block(("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,$,.T.);"))
        self.assertEqual((got["bodies"], got["faces"], got["failed_faces"]), (1, 6, 2))
        # OCCT gives the damaged face a surface without an end, which must not become the size of the part.
        whole = json.loads((MODELS / "expected.json").read_text())["block.step"]["envelope_mm"]
        for g, w in zip(size(got["envelope"]), whole, strict=True):
            self.assertAlmostEqual(g, w, delta=1e-6)

    def test_a_lost_hole_counts_as_failed(self):
        """Without the edge of the hole, the reader fills the hole in and says nothing."""
        got = self.changed_block(("#265 = EDGE_CURVE('',#266,#266,#268,.T.);", "#265 = EDGE_CURVE('',#266,#266,$,.T.);"), model="tiny.step")
        self.assertEqual((got["bodies"], got["faces"], got["failed_faces"]), (1, 7, 2))

    def test_half_a_hole_counts_as_failed(self):
        """The hole in the top face is made of two arcs here, and one of them has no curve."""
        got = self.changed_block(("#263 = EDGE_LOOP('',(#264));", "#263 = EDGE_LOOP('',(#264,#9001));"),
                                 ("#264 = ORIENTED_EDGE('',*,*,#265,.T.);", "#264 = ORIENTED_EDGE('',*,*,#9002,.T.);"), model="tiny.step", extra="""#9001 = ORIENTED_EDGE('',*,*,#9004,.T.);
#9002 = EDGE_CURVE('',#266,#9003,#269,.T.);
#9003 = VERTEX_POINT('',#9005);
#9004 = EDGE_CURVE('',#9003,#266,$,.T.);
#9005 = CARTESIAN_POINT('',(2.E-02,0.,5.E-02));
""")
        self.assertEqual((got["bodies"], got["faces"], got["failed_faces"]), (1, 7, 1))

    def test_the_same_part_loose_and_in_a_group(self):
        """The first copy of the core in the parent's shape is not the one that belongs to the group."""
        got = self.changed_block(model="nested_boxes.step", extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9004 = PRODUCT_DEFINITION_SHAPE('','',#9003);
#9005 = SHAPE_DEFINITION_REPRESENTATION(#9004,#9006);
#9006 = SHAPE_REPRESENTATION('',(#9010,#9011),#675);
#9010 = MAPPED_ITEM('',#9007,#9021);
#9011 = MAPPED_ITEM('',#9008,#9022);
#9007 = REPRESENTATION_MAP(#11,#1362);
#9008 = REPRESENTATION_MAP(#11,#9106);
#9101 = PRODUCT('group','group','',(#8));
#9102 = PRODUCT_DEFINITION_FORMATION('','',#9101);
#9103 = PRODUCT_DEFINITION('design','',#9102,#9);
#9104 = PRODUCT_DEFINITION_SHAPE('','',#9103);
#9105 = SHAPE_DEFINITION_REPRESENTATION(#9104,#9106);
#9106 = SHAPE_REPRESENTATION('',(#9110,#9111),#675);
#9110 = MAPPED_ITEM('',#9007,#11);
#9111 = MAPPED_ITEM('',#9107,#9023);
#9107 = REPRESENTATION_MAP(#11,#688);
#9021 = AXIS2_PLACEMENT_3D('',#9031,#9041,#9042);
#9022 = AXIS2_PLACEMENT_3D('',#9032,#9041,#9042);
#9023 = AXIS2_PLACEMENT_3D('',#9033,#9041,#9042);
#9031 = CARTESIAN_POINT('',(100.,0.,0.));
#9032 = CARTESIAN_POINT('',(200.,0.,0.));
#9033 = CARTESIAN_POINT('',(0.,50.,0.));
#9041 = DIRECTION('',(0.,0.,1.));
#9042 = DIRECTION('',(1.,0.,0.));
#9050 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#9103,$);
#9051 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#9003,#1357,$);
#9052 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('3','','',#9103,#1357,$);
#9053 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('4','','',#9103,#683,$);
""")
        # The outer shell on its own, a core at 100, and at 200 the group: a core, and a middle shell beside it.
        self.assertEqual((got["bodies"], got["unique_bodies"], got["unplaced_parts"]), (4, 3, 0))
        for g, w in zip(sum(got["envelope"], []), (-30, -30, -30, 220, 70, 30), strict=True):
            self.assertAlmostEqual(g, w, delta=1e-6)

    def test_an_unreadable_place_is_mentioned(self):
        got = self.changed_block(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9004 = PRODUCT_DEFINITION_SHAPE('','',#9003);
#9005 = SHAPE_DEFINITION_REPRESENTATION(#9004,#9006);
#9006 = SHAPE_REPRESENTATION('',(#11),#345);
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#5,$);
#9031 = PRODUCT_DEFINITION_SHAPE('','',#9030);
#9032 = CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#9033,#9031);
#9033 = ( REPRESENTATION_RELATIONSHIP('','',#10,#9006) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#9034) SHAPE_REPRESENTATION_RELATIONSHIP() );
#9034 = ITEM_DEFINED_TRANSFORMATION('','',$,#11);
""")
        self.assertEqual((got["bodies"], got["unplaced_parts"]), (1, 1))

    def test_parts_placed_as_mapped_items(self):
        """Another way to write an assembly: the parent's own shape repeats the part, and the relations carry no place."""
        got = self.changed_block(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9004 = PRODUCT_DEFINITION_SHAPE('','',#9003);
#9005 = SHAPE_DEFINITION_REPRESENTATION(#9004,#9006);
#9006 = SHAPE_REPRESENTATION('',(#9010,#9011),#345);
#9007 = REPRESENTATION_MAP(#11,#10);
#9010 = MAPPED_ITEM('',#9007,#9020);
#9011 = MAPPED_ITEM('',#9007,#9021);
#9020 = AXIS2_PLACEMENT_3D('',#9022,#9024,#9025);
#9021 = AXIS2_PLACEMENT_3D('',#9023,#9024,#9025);
#9022 = CARTESIAN_POINT('',(100.,0.,0.));
#9023 = CARTESIAN_POINT('',(200.,0.,0.));
#9024 = DIRECTION('',(0.,0.,1.));
#9025 = DIRECTION('',(1.,0.,0.));
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#5,$);
#9031 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#9003,#5,$);
""")
        self.assertEqual((got["bodies"], got["unique_bodies"]), (2, 1))
        for g, w in zip(sum(got["envelope"], []), (95, -10, -15, 205, 10, 15), strict=True):
            self.assertAlmostEqual(g, w, delta=1e-6)

    def test_parts_without_a_place_are_mentioned(self):
        got = self.changed_block(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#5,$);
""")
        self.assertEqual((got["bodies"], got["unplaced_parts"]), (1, 1))

    def test_any_number_of_threads_gives_the_same(self):
        """A small PC or a virtual machine has fewer threads than the PC this was made on."""
        from same import result
        for name in ("nested_assembly_colors.step", "nested_boxes.step", "trimmed_distance.step"):
            expected = result(KERNEL, MODELS / name)
            self.assertEqual(expected["exit code"], 0, name)
            for threads in ("1", "2", "3", "64"):
                self.assertEqual(result(KERNEL, MODELS / name, "--threads", threads), expected, f"{name} with {threads}")

    def test_hidden_bodies_come_last(self):
        """Nobody waits for them, so they come at once in the fine version. The result is the same as without that."""
        text = (MODELS / "nested_boxes.step").read_text()
        styles = dict(zip(("core", "middle", "outer"), re.findall(r"#\d+(?= = STYLED_ITEM)", text)))
        self.assertEqual(len(styles), 3)

        def bodies(*hidden):
            line = f"#99999 = INVISIBILITY(({','.join(styles[name] for name in hidden)}));\n" if hidden else ""
            with tempfile.TemporaryDirectory() as folder:
                file = Path(folder) / "hidden.step"
                file.write_text(text.replace("ENDSEC;\nEND-ISO", f"{line}ENDSEC;\nEND-ISO"))
                run = subprocess.run([KERNEL, "load", file, "--preview", "--threads", "1"], capture_output=True, timeout=60)
            self.assertEqual(run.returncode, 0, run.stderr)
            order, fine, at = [], {}, 0
            while at < len(run.stdout):
                kind, length = struct.unpack_from("<II", run.stdout, at)
                data, at = run.stdout[at + 8:at + 8 + length], at + 8 + length
                if kind == 1:
                    names = [body["name"] for body in json.loads(data)["bodies"]]
                elif kind == 2:
                    body, stage = struct.unpack_from("<II", data)
                    order.append((names[body].split()[0], stage))
                    if stage == 2:
                        fine[body] = data
            return order, fine

        everything, fine = bodies()
        self.assertEqual([stage for name, stage in everything if name == "outer"], [0, 1, 2])
        order, same = bodies("outer")  # the largest, which would be the first
        self.assertEqual([stage for _, stage in order], [0, 0, 1, 1, 2, 2, 2], order)
        self.assertEqual((order[-1], len(order)), (("outer", 2), 7))
        self.assertEqual(same, fine)
        self.assertEqual(sorted(bodies(*styles)[0]), [("core", 2), ("middle", 2), ("outer", 2)], "a file can hide everything")

    def test_the_side_of_an_extruded_or_turned_curve(self):
        """OCCT takes too few points along the curve, in the careful way up to 61 % off. The cylinder gets other sides here."""
        text = (MODELS / "cylinder.step").read_text()

        def changed(*changes):
            result = text
            for old, new in (("#22,#24,#26", "#22,#24,#27"), ("#24,#24,#52", "#24,#24,#53"), ("#22,#22,#80", "#22,#22,#81"), *changes):
                self.assertEqual(result.count(old), 1, old)
                result = result.replace(old, new)  # the first three leave out the places on the cylinder's surface
            return result

        def spline(number, points):
            """Cubic curves in a row, each with four of the points."""
            pieces = (len(points) - 1) // 3
            names = ",".join(f"#{number + i}" for i in range(len(points)))
            knots = ",".join(f"{i}." for i in range(pieces + 1))
            lines = "".join(f"\n#{number + i} = CARTESIAN_POINT('',({x:.12f},{y:.12f},{z:.12f}));" for i, (x, y, z) in enumerate(points))
            return f"B_SPLINE_CURVE_WITH_KNOTS('',3,({names}),.UNSPECIFIED.,.F.,.F.,({','.join(['4'] + ['3'] * (pieces - 1) + ['4'])}),({knots}),.UNSPECIFIED.);{lines}"

        def walk(points, steps=5000):
            for i in range(0, len(points) - 1, 3):
                for t in (step / steps for step in range(steps)):
                    weights = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
                    yield [sum(w * p[axis] for w, p in zip(weights, points[i:i + 4])) for axis in range(3)]
            yield points[-1]

        def summed(points, size):
            """Of all short pieces, the length times the size in the middle."""
            points = list(points)
            return sum(math.dist(p, q) * size([(a + b) / 2 for a, b in zip(p, q)]) for p, q in zip(points, points[1:]))

        def extruded(low, high, slope):
            side = ("#32 = CYLINDRICAL_SURFACE('',#33,5.);", "#32 = SURFACE_OF_LINEAR_EXTRUSION('',#81,#29);")
            return changed(side, ("#23 = CARTESIAN_POINT('',(5.,0.,0.));", "#23 = CARTESIAN_POINT('',(10.,0.,0.));"),
                           ("#25 = CARTESIAN_POINT('',(5.,0.,20.));", f"#25 = CARTESIAN_POINT('',(10.,0.,{20 + 10 * slope}));"),
                           ("#28 = CARTESIAN_POINT('',(5.,0.,0.));", "#28 = CARTESIAN_POINT('',(10.,0.,0.));"),
                           ("#69 = DIRECTION('',(0.,0.,1.));", f"#69 = DIRECTION('',({-slope:.1f},0.,1.));"),
                           ("#70 = DIRECTION('',(1.,0.,-0.));", f"#70 = DIRECTION('',(1.,0.,{slope:.1f}));"),
                           ("CIRCLE('',#82,5.);", low), ("CIRCLE('',#54,5.);", high))

        def outline(waves):
            """Through points on a circle of 10 mm, each time in another direction."""
            points = []
            for i in range(waves + 1):
                angle, lean = 2 * math.pi * i / waves, (1 if i % 2 else -1) * math.pi / 3
                x, y = 10 * math.cos(angle), 10 * math.sin(angle)
                dx, dy = -20 / waves * math.sin(angle + lean), 20 / waves * math.cos(angle + lean)
                points += [(x - dx, y - dy, 0), (x, y, 0), (x + dx, y + dy, 0)]
            return points[1:-1]

        around = [(10 * math.cos(t), 5 * math.sin(t), 0) for t in (2 * math.pi * i / 30000 for i in range(30001))]
        cases = {"ellipse": (extruded("ELLIPSE('',#82,10.,5.);", "ELLIPSE('',#54,10.,5.);", 0), summed(around, lambda p: 20))}
        for name, waves, slope in (("spline", 4, 0), ("slanted", 4, 0.5), ("waves", 24, 0), ("slanted waves", 24, 0.5)):
            points = outline(waves)
            top = [(x, y, 20 + slope * x) for x, y, _ in points]
            cases[name] = extruded(spline(9000, points), spline(9500, top), slope), summed(walk(points), lambda p: 20 + slope * p[0])
        vase = [(5, 0, 0), (12, 0, 6), (2, 0, 14), (5, 0, 20)]
        turned = changed(("LINE('',#28,#29);", spline(9000, vase)), ("#32 = CYLINDRICAL_SURFACE('',#33,5.);", "#32 = SURFACE_OF_REVOLUTION('',#27,#9100);\n#9100 = AXIS1_PLACEMENT('',#12,#13);"))
        cases["turned"] = turned, summed(walk(vase), lambda p: 2 * math.pi * p[0])
        for name in ("ellipse", "turned"):  # without the upper edge there is no area, but OCCT is sure of 0
            cases[name + " without an end"] = cases[name][0].replace("(#20,#50,#77,#78)", "(#20,#77,#78)"), None
        for name, (model, want) in cases.items():
            with self.subTest(name), tempfile.TemporaryDirectory() as folder:
                file = Path(folder) / "side.step"
                file.write_text(model)
                run = subprocess.run([KERNEL, "load", file], capture_output=True, timeout=60)
                self.assertEqual(run.returncode, 0, run.stderr)
                start = 8 + struct.unpack_from("<I", run.stdout, 4)[0] + 8  # the structure comes first, then the body
                self.assertEqual(struct.unpack_from("<8I", run.stdout, start)[4], 3)
                side = struct.unpack_from("<8Id", run.stdout, start + 104)  # the first face
                if want is None:
                    self.assertEqual(side[6] & 32, 32, "rough")
                    continue
                # OCCT works out where a slanted end is on the surface, and that is an approximation
                self.assertAlmostEqual(side[8] / want, 1, delta=1e-5 if "slanted" in name else 1e-6)
                self.assertEqual(side[6], 0, "nothing wrong, and not rough")

    def test_preview_survives_faces_without_a_size(self):
        """Before repair, faces can be empty or endless. The owner's file is not in git, so skip without it."""
        file = ROOT / "benchmarks/speed/KR600_R2830-4.stp"
        if not file.exists():
            self.skipTest(f"{file} is not here")
        run = bench(file, "--preview")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertLessEqual(json.loads(run.stdout)["failed_faces"], 10)


class Distances(unittest.TestCase):
    """The faces are found by their tables in crates/core/tests/kernel.rs. Here: what OCCT alone gets wrong, and bad input."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)

    def exact(self, name):
        out = self.dir / f"{name}.brep"
        self.assertEqual(bench(MODELS / f"{name}.step", "--exact", out).returncode, 0)
        return out

    def ask(self, exact, a, b, move=(0, 0, 0), turn=((1, 0, 0), (0, 1, 0), (0, 0, 1))):
        place = ",".join(str(v) for row, d in zip(turn, move) for v in (*row, d))
        return subprocess.run([KERNEL, "measure", exact, a, b, place], capture_output=True, timeout=60)

    def distance(self, *question):
        run = self.ask(*question)
        self.assertEqual(run.returncode, 0, run.stderr)
        return json.loads(run.stdout[8:])

    def test_balls_that_touch_nothing_cross_or_contain_each_other(self):
        ball = self.exact("sphere")  # radius 12
        for move, want in (((30, 0, 0), 6), ((0, 0, 25), 1), ((5, 0, 0), 0), ((3, 4, 10), 0)):
            with self.subTest(move):
                got = self.distance(ball, "f0.0", "f0.0", move)
                self.assertAlmostEqual(got["distance"], want, delta=1e-6)
                self.assertAlmostEqual(math.dist(*got["points"]), want, delta=1e-6)
        self.assertAlmostEqual(self.distance(ball, "p20,0,0", "b0")["distance"], 8, delta=1e-6)
        self.assertAlmostEqual(self.distance(ball, "p1,2,3", "b0")["distance"], 0, delta=1e-6)  # inside the solid
        self.assertAlmostEqual(self.distance(ball, "p1,2,3", "f0.0")["distance"], 12 - math.sqrt(14), delta=1e-6)  # to its surface

    def both(self, first, second):
        """The exact geometry of two STEP files as the bodies b0 and b1 of one."""
        file, exact = self.dir / "both.step", self.dir / "both.brep"
        file.write_text(first[:first.index("ENDSEC;\nEND-ISO")] + re.sub(r"#(\d+)", r"#1000\1", second[second.index("DATA;") + 5:]))
        run = bench(file, "--exact", exact)
        self.assertEqual((json.loads(run.stdout)["bodies"], json.loads(run.stdout)["failed_faces"]), (2, 0))
        return exact

    def test_a_turned_cylinder_beside_a_cone(self):
        """OCCT alone finds a place on the cone that is not the closest one."""
        cone, cylinder = ((MODELS / f"{name}.step").read_text() for name in ("cone", "cylinder"))
        for old, new in (("(4.,-9.797174393179E-16,15.)", "(0.,0.,25.)"), ("(#20,#54,#77,#104)", "(#54,#77,#104)"), ("(#17,#105,#109)", "(#17,#109)")):
            self.assertEqual(cone.count(old), 1, old)
            cone = cone.replace(old, new)  # up to its tip, so without the face on top
        both = self.both(cone, cylinder)

        def search(cos, sin, move):
            """From points all over the cone (radius 10, height 25), the distance to the cylinder (radius 5, height 20) by its formula."""
            def apart(t, angle):  # t goes from the middle of the foot to its edge, and on to the tip
                r, z = (10 * t, 0) if t < 1 else (10 * (2 - t), 25 * (t - 1))
                x, y, z = r * math.cos(angle) - move[0], r * math.sin(angle) - move[1], z - move[2]
                y, z = cos * y + sin * z, cos * z - sin * y
                return math.hypot(max(math.hypot(x, y) - 5, 0), max(z - 20, -z, 0))
            best, reach = (math.inf, 1, 0), 1
            while reach > 1e-9:
                steps = [i / 20 * reach for i in range(-20, 21)]
                near = min((apart(t, angle), t, angle) for i in steps for t in [min(max(best[1] + i, 0), 2)] for angle in [best[2] + j * math.pi for j in steps])
                if near[0] < best[0]:
                    best = near
                else:
                    reach /= 4
            return best[0]

        for degrees, move in ((30, (30, 20, 30)), (45, (30, 30, 20)), (60, (0, 30, 20)), (90, (20, 30, 30))):
            with self.subTest(degrees=degrees, move=move):
                cos, sin = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
                got = self.distance(both, "b0", "b1", move, ((1, 0, 0), (0, cos, -sin), (0, sin, cos)))
                self.assertAlmostEqual(got["distance"], search(cos, sin, move), delta=1e-6)
                self.assertAlmostEqual(math.dist(*got["points"]), got["distance"], delta=1e-9)

    def test_a_ball_beside_a_turned_ellipse(self):
        """OCCT alone takes some places beside it for places inside it, and says 0."""
        ball = (MODELS / "sphere.step").read_text()  # radius 12
        egg = ball
        for old, new in (("-1.799711739194E-31,-12.)", "0.,-20.)"), ("#22 = SPHERICAL_SURFACE('',#23,12.);", """#22 = SURFACE_OF_REVOLUTION('',#90,#93);
#90 = ELLIPSE('',#91,30.,20.);
#91 = AXIS2_PLACEMENT_3D('',#24,#92,#26);
#92 = DIRECTION('',(0.,-1.,0.));
#93 = AXIS1_PLACEMENT('',#24,#25);""")):
            self.assertEqual(egg.count(old), 1, old)
            egg = egg.replace(old, new)
        both = self.both(egg, ball)
        places = [((3, 1, 2), 0)]  # inside
        for t in range(-75, 90, 15):  # on the normal of the ellipse, 2.5 mm from it
            t = math.radians(t)
            x, z = math.cos(t) / 30, math.sin(t) / 20
            out = (2.5 + 12) / math.hypot(x, z)
            r = 30 * math.cos(t) + out * x
            places += [((r * math.cos(u), r * math.sin(u), 20 * math.sin(t) + out * z), 2.5) for u in (0, 1, 3)]
        for move, want in places:
            with self.subTest(move):
                back = self.distance(both, "b1", "b0", [-v for v in move])
                for got in (self.distance(both, "b0", "b1", move), back):
                    self.assertAlmostEqual(got["distance"], want, delta=1e-6)
                    self.assertAlmostEqual(math.dist(*got["points"]), want, delta=1e-6)
                    self.assertTrue(got["exact"])

    def test_two_rings_that_are_close_in_two_places(self):
        """OCCT alone finds the other place, 0.87 mm apart."""
        c, s, move = math.cos(math.radians(15)), math.sin(math.radians(15)), (-10, 30, 15)
        turn = ((c, -s * c, s * s), (s, c * c, -c * s), (0, s, c))
        def apart(t):  # from the middle line of the second ring (radius 20, 5 thick) to the one of the first
            x, y, z = (20 * (row[0] * math.cos(t) + row[1] * math.sin(t)) + d for row, d in zip(turn, move))
            return math.hypot(math.hypot(x, y) - 20, z)
        best, reach = 0, math.pi
        while reach > 1e-10:
            best, reach = min((best + i / 100 * reach for i in range(-100, 101)), key=apart), reach / 20
        got = self.distance(self.exact("torus"), "b0", "b0", move, turn)
        self.assertAlmostEqual(got["distance"], apart(best) - 10, delta=1e-6)
        self.assertTrue(got["exact"])

    def test_bad_questions(self):
        block = self.exact("block")
        broken = self.dir / "broken.brep"
        broken.write_bytes(block.read_bytes()[:500])
        for question in ((block, "f0.99", "b0"), (block, "b7", "b0"), (block, "x0", "b0"), (block, "", "b0"), (block, "f0", "b0"),
                         (self.dir / "missing.brep", "b0", "b0"), (broken, "b0", "b0"), (MODELS / "block.step", "b0", "b0")):
            with self.subTest(question):
                run = self.ask(*question)
                self.assertEqual((run.returncode, run.stdout), (2, b""), run)
                self.assertIn(b"error:", run.stderr)
        self.assertEqual(subprocess.run([KERNEL, "measure", block, "b0", "b0", "1,2"], capture_output=True).returncode, 2)
        self.assertTrue(broken.exists() and (MODELS / "block.step").exists(), "the kernel never deletes what it reads")

    def test_bad_cuts(self):
        """A cut that makes no sense has no lines, and the others are still answered."""
        block = self.exact("block")
        cut = lambda exact, *cuts: subprocess.run([KERNEL, "section", exact, *cuts], capture_output=True, timeout=60)
        good = cut(block, "0:0,0,1,5")
        self.assertEqual(good.returncode, 0, good.stderr)
        for bad in ("", "0", "0:", "x:0,0,1,5", "99:0,0,1,5", "-1:0,0,1,5", "0:0,0,1", "0:0,0,0,5", "0:nan,0,1,5", "0:0,0,1,nan", "0:0,0,1,inf", "0:0,0,1,1e300"):
            with self.subTest(bad):
                run = cut(block, bad, "0:0,0,1,5")
                self.assertIn(run.returncode, (0, 2), run)
                if run.returncode == 0:
                    self.assertGreater(len(run.stdout), len(good.stdout), "both cuts have an answer")
                else:
                    self.assertIn(b"error:", run.stderr)
        # Ready-made triangles have no surface that could be cut.
        mesh = self.dir / "triangles.brep"
        KnownAnswers.triangles(self, "--exact", mesh)
        one, two = cut(mesh, "0:0,0,1,5"), cut(mesh, "0:0,0,1,5", "0:1,0,0,2")
        self.assertEqual((one.returncode, two.returncode), (0, 0), two)
        self.assertGreater(len(two.stdout), len(one.stdout), "both cuts have an answer")
        broken = self.dir / "broken.brep"
        broken.write_bytes(block.read_bytes()[:500])
        for file in (self.dir / "missing.brep", broken, MODELS / "block.step"):
            run = cut(file, "0:0,0,1,5")
            self.assertEqual((run.returncode, run.stdout), (2, b""), run)
            self.assertIn(b"error:", run.stderr)


class BadInput(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)

    def assert_clean_error(self, path):
        run = bench(path)
        self.assertEqual(run.returncode, 2, run)
        self.assertEqual(run.stdout, b"")
        self.assertIn(b"error:", run.stderr)

    def test_a_file_opens_even_if_nothing_can_be_kept(self):
        """As on a full disk. Only measuring some distances needs the exact shapes."""
        run = bench(MODELS / "block.step", "--exact", Path(tempfile.gettempdir()) / "not there/block.exact")
        self.assertEqual(run.returncode, 0, run.stderr)

    def test_missing_empty_and_not_step(self):
        self.assert_clean_error(self.dir / "missing.step")
        for name, data in {"empty.step": b"", "text.step": b"hello\n" * 100, "binary.step": bytes(range(256)) * 50}.items():
            (self.dir / name).write_bytes(data)
            with self.subTest(name):
                self.assert_clean_error(self.dir / name)

    def test_truncated(self):
        whole = (MODELS / "nested_boxes.step").read_bytes()
        for percent in (10, 50, 90, 99):
            with self.subTest(percent):
                path = self.dir / "cut.step"
                path.write_bytes(whole[: len(whole) * percent // 100])
                self.assert_clean_error(path)

    def test_unicode_and_spaces_in_path(self):
        path = self.dir / "Teil größe 部品.step"
        shutil.copy(MODELS / "block.step", path)
        self.assertEqual(bench(path).returncode, 0)


if __name__ == "__main__":
    if sys.argv[1:] and sys.argv[1].endswith(".exe"):
        KERNEL = Path(sys.argv.pop(1)).resolve()
    unittest.main()
